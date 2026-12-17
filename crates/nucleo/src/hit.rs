//! Um produto em uma loja ("hit" da API): leitura tolerante e regras por loja.

use serde_json::Value;

use crate::valores::{Medida, Unidade, medida_base, num};

/// Campanha ativa no produto (campaignsData nao vazio).
#[derive(Debug, Clone, PartialEq)]
pub struct Campanha {
    pub id: String,
    pub titulo: String,
    pub inicio: Option<String>,
    pub fim: Option<String>,
    /// "Leve N, ganhe R" do proprio produto: preco unitario efetivo (reais, como no Python).
    pub unitario: Option<f64>,
    pub leve: Option<f64>,
}

/// Produto numa loja, como veio da API. Valores em reais (f64) so ate a conversao
/// para centavos no resumo.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub barcode: String,
    pub nome: Option<String>,
    pub de: Option<f64>,
    pub sale_price: Option<f64>,
    pub estoque: Option<f64>,
    pub sem_estoque_ok: bool,
    pub for_sale: Option<bool>,
    pub ativo: Option<bool>,
    pub granel: bool,
    pub porcao_g: Option<f64>,
    pub medida: Option<Medida>,
    pub market_id: Option<String>,
    pub object_id: Option<String>,
    pub foto: Option<String>,
    pub campanha: Option<Campanha>,
}

/// Texto de um campo: string como veio; numero vira texto; o resto, nenhum.
fn texto(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn booleano(v: Option<&Value>) -> Option<bool> {
    v.and_then(Value::as_bool)
}

/// Texto "verdadeiro" no sentido do Python (nao vazio).
fn texto_cheio(v: Option<&Value>) -> Option<String> {
    texto(v).filter(|s| !s.is_empty())
}

fn ler_campanha(c: &Value, barcode: &str, por: Option<f64>) -> Option<Campanha> {
    let c = match c {
        Value::Array(l) => l.first()?,
        outro => outro,
    };
    let obj = c.as_object()?;
    let titulo_api = texto_cheio(obj.get("title")).or_else(|| texto_cheio(obj.get("name")));
    if titulo_api.is_none() && texto_cheio(obj.get("campaignType")).is_none() {
        return None;
    }
    let titulo = titulo_api.unwrap_or_else(|| "campanha".to_string());
    let inicio = texto(obj.get("startDate"));
    let id = texto_cheio(obj.get("id")).unwrap_or_else(|| {
        format!(
            "{}|{}",
            titulo,
            inicio.clone().unwrap_or_else(|| "None".to_string())
        )
    });
    let mut info = Campanha {
        id,
        titulo,
        inicio,
        fim: texto(obj.get("endDate")),
        unitario: None,
        leve: None,
    };
    if obj.get("campaignType").and_then(Value::as_str)
        == Some("GMCORE_TAKE_PRODUCT_RECEIVE_PRODUCT")
    {
        let primeiro = |k: &str| {
            obj.get(k)
                .and_then(|l| l.as_array())
                .and_then(|l| l.first())
                .cloned()
        };
        let o = primeiro("originItems").unwrap_or(Value::Null);
        let t = primeiro("targetItems").unwrap_or(Value::Null);
        let n = o.get("trigger").and_then(num);
        let r = t.get("quantityToReceive").and_then(num);
        let bc_de = |x: &Value| texto(x.get("detail").and_then(|d| d.get("barcode")));
        let mesmo = bc_de(&o).as_deref() == Some(barcode) && bc_de(&t).as_deref() == Some(barcode);
        if let (Some(n), Some(r), Some(p)) = (n, r, por)
            && n != 0.0
            && r != 0.0
            && n > r
            && mesmo
        {
            info.unitario = Some(p * (n - r) / n);
            info.leve = Some(n);
        }
    }
    Some(info)
}

impl Hit {
    /// Le um hit; None so quando nao e um objeto JSON.
    pub fn de_json(v: &Value) -> Option<Hit> {
        let o = v.as_object()?;
        let g = |k: &str| o.get(k);
        let barcode = texto(g("barcode")).unwrap_or_else(|| "None".to_string());
        let mut h = Hit {
            nome: texto(g("name")),
            de: g("price").and_then(num),
            sale_price: g("sale_price").and_then(num),
            estoque: g("amount_in_stock").and_then(num),
            sem_estoque_ok: g("available_without_stock").is_some_and(verdadeiro),
            for_sale: booleano(g("for_sale")),
            ativo: booleano(g("is_active")),
            granel: g("is_bulk").is_some_and(verdadeiro),
            porcao_g: g("bulk_portion").and_then(num),
            medida: medida_base(
                g("measure").unwrap_or(&Value::Null),
                &texto(g("measure_type")).unwrap_or_default(),
            ),
            market_id: texto(g("market_id")),
            object_id: texto_cheio(g("objectID")).or_else(|| texto_cheio(g("id"))),
            foto: texto_cheio(g("small_image"))
                .or_else(|| texto_cheio(g("image")))
                .and_then(|u| url_http(&u)),
            campanha: None,
            barcode,
        };
        h.campanha = g("campaignsData").and_then(|c| ler_campanha(c, &h.barcode, preco_por(&h)));
        Some(h)
    }
}

/// Valor "verdadeiro" do Python (bool, numero nao zero, texto/lista nao vazios).
fn verdadeiro(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// Preco efetivo: sale_price ("por"); se faltar ou nao for positivo, price.
pub fn preco_por(h: &Hit) -> Option<f64> {
    [h.sale_price, h.de]
        .into_iter()
        .flatten()
        .find(|v| *v > 0.0)
}

pub fn disponivel(h: &Hit) -> bool {
    if h.for_sale == Some(false) || h.ativo == Some(false) {
        return false;
    }
    match h.estoque {
        None => true,
        Some(e) => e > 0.0 || h.sem_estoque_ok,
    }
}

/// Medida de venda: granel usa a porcao da loja (gramas); senao measure/measure_type.
pub fn medida_hit(h: &Hit) -> Option<Medida> {
    if h.granel
        && let Some(g) = h.porcao_g
        && g > 0.0
    {
        return Some(Medida {
            valor: g / 1000.0,
            unidade: Unidade::Kg,
        });
    }
    h.medida
}

/// URL so se for http(s).
pub fn url_http(u: &str) -> Option<String> {
    let u = u.trim();
    let l = u.to_ascii_lowercase();
    (l.starts_with("http://") || l.starts_with("https://")).then(|| u.to_string())
}

fn escapar(s: &str) -> String {
    let mut saida = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            saida.push(b as char);
        } else {
            saida.push_str(&format!("%{b:02X}"));
        }
    }
    saida
}

pub const URL_PRODUTO: &str = "https://mateusmais.com.br/produtos/";
pub const FEED_LINK: &str = "https://mateusmais.com.br/";

/// Link do produto no site, com os ids escapados.
pub fn link_produto(market_id: &str, object_id: &str) -> String {
    format!("{URL_PRODUTO}{}/{}", escapar(market_id), escapar(object_id))
}

/// O hit do barcode pedido: com estoque primeiro, depois o mais barato.
pub fn melhor_hit(hits: &[Hit], bc: &str) -> Option<Hit> {
    let mut certos: Vec<&Hit> = hits.iter().filter(|h| h.barcode == bc).collect();
    certos.sort_by(|a, b| {
        let ka = (!disponivel(a), preco_por(a).unwrap_or(1e9));
        let kb = (!disponivel(b), preco_por(b).unwrap_or(1e9));
        ka.0.cmp(&kb.0).then(ka.1.total_cmp(&kb.1))
    });
    certos.first().map(|h| (*h).clone())
}

#[cfg(test)]
pub(crate) mod testes {
    use super::*;
    use serde_json::json;

    /// Igual ao _hit_teste do Python.
    #[allow(clippy::too_many_arguments)]
    pub fn hit_json(
        m: &str,
        bc: &str,
        de: f64,
        por: f64,
        est: f64,
        med: f64,
        tipo: &str,
        camp: Value,
    ) -> Value {
        json!({"market_id": m, "barcode": bc, "price": de, "sale_price": por, "amount_in_stock": est,
               "measure": med, "measure_type": tipo, "for_sale": true, "is_active": true, "objectID": "o1",
               "name": "Refrigerante Coca-Cola Zero 2L", "campaignsData": camp})
    }

    pub fn hit(m: &str, por: f64, est: f64) -> Hit {
        Hit::de_json(&hit_json(m, "111", 10.0, por, est, 2.0, "L", json!({}))).unwrap()
    }

    pub fn camp_leve6() -> Value {
        json!({"id": "c1", "title": "Leve 6 & Pague 4", "campaignType": "GMCORE_TAKE_PRODUCT_RECEIVE_PRODUCT",
               "startDate": "2026-11-03", "endDate": "2026-11-10",
               "originItems": [{"trigger": 6, "detail": {"barcode": "111"}}],
               "targetItems": [{"quantityToReceive": 2, "detail": {"barcode": "111"}}]})
    }

    pub fn granel_json(m: &str, de: f64, por: f64, porcao: f64, est: f64) -> Value {
        json!({"market_id": m, "barcode": "8183", "price": de, "sale_price": por, "bulk_price": 109.89,
               "is_bulk": true, "bulk_portion": porcao, "physical_bulk_portion": 1000, "measure": 1,
               "measure_type": "porção", "amount_in_stock": est, "for_sale": true, "is_active": true,
               "objectID": "g1", "name": "Filé De Salmão Premium", "campaignsData": {}})
    }

    #[test]
    fn campanha_vazia_nao_e_campanha_e_leve6_calcula_unitario() {
        assert!(hit("m0", 9.0, 5.0).campanha.is_none());
        let h = Hit::de_json(&hit_json(
            "m0",
            "111",
            10.0,
            9.0,
            5.0,
            2.0,
            "L",
            camp_leve6(),
        ))
        .unwrap();
        let c = h.campanha.unwrap();
        assert!((c.unitario.unwrap() - 6.0).abs() < 1e-9);
        assert_eq!(c.leve, Some(6.0));
        assert_eq!(c.id, "c1");
        assert_eq!(c.titulo, "Leve 6 & Pague 4");
    }

    #[test]
    fn campanha_sem_id_usa_titulo_e_inicio_e_lista_vale_o_primeiro() {
        let camp = json!([{"title": "Oferta", "startDate": "2026-12-01"}]);
        let h = Hit::de_json(&hit_json("m0", "111", 10.0, 9.0, 5.0, 2.0, "L", camp)).unwrap();
        let c = h.campanha.unwrap();
        assert_eq!(c.id, "Oferta|2026-12-01");
        assert!(c.unitario.is_none());
    }

    #[test]
    fn granel_mede_pela_porcao_e_sem_granel_pela_measure() {
        let g = Hit::de_json(&granel_json("m0", 175.82, 175.82, 1600.0, 5.0)).unwrap();
        assert_eq!(
            medida_hit(&g),
            Some(Medida {
                valor: 1.6,
                unidade: Unidade::Kg
            })
        );
        assert_eq!(
            medida_hit(&hit("m0", 9.0, 5.0)),
            Some(Medida {
                valor: 2.0,
                unidade: Unidade::L
            })
        );
    }

    #[test]
    fn preco_por_usa_sale_price_e_cai_para_price() {
        assert_eq!(preco_por(&hit("m0", 9.0, 5.0)), Some(9.0));
        let h = Hit::de_json(&json!({"barcode": "1", "price": 10.0, "sale_price": 0})).unwrap();
        assert_eq!(preco_por(&h), Some(10.0));
        let h = Hit::de_json(&json!({"barcode": "1", "price": "nan"})).unwrap();
        assert_eq!(preco_por(&h), None);
    }

    #[test]
    fn disponibilidade() {
        assert!(disponivel(&hit("m0", 9.0, 5.0)));
        assert!(!disponivel(&hit("m0", 9.0, 0.0)));
        let h = Hit::de_json(
            &json!({"barcode": "1", "amount_in_stock": 0, "available_without_stock": true}),
        )
        .unwrap();
        assert!(disponivel(&h));
        let h = Hit::de_json(&json!({"barcode": "1"})).unwrap();
        assert!(disponivel(&h));
        let h = Hit::de_json(&json!({"barcode": "1", "for_sale": false})).unwrap();
        assert!(!disponivel(&h));
        let h = Hit::de_json(&json!({"barcode": "1", "is_active": false})).unwrap();
        assert!(!disponivel(&h));
    }

    #[test]
    fn urls_so_http_e_ids_escapados() {
        assert_eq!(url_http("javascript:alert(1)"), None);
        assert_eq!(url_http("data:text/html,x"), None);
        assert_eq!(
            url_http(" https://x/a.png").as_deref(),
            Some("https://x/a.png")
        );
        assert_eq!(
            link_produto("m0", "a/b?c"),
            "https://mateusmais.com.br/produtos/m0/a%2Fb%3Fc"
        );
    }

    #[test]
    fn barcode_numerico_vira_texto_e_nao_objeto_e_none() {
        let h = Hit::de_json(&json!({"barcode": 7894900701517u64})).unwrap();
        assert_eq!(h.barcode, "7894900701517");
        assert!(Hit::de_json(&json!([1])).is_none());
    }

    #[test]
    fn melhor_hit_prefere_disponivel_e_mais_barato() {
        let a = hit("m0", 9.0, 0.0);
        let b = hit("m0", 9.5, 5.0);
        let c = hit("m0", 9.2, 5.0);
        let mut outro = hit("m0", 1.0, 5.0);
        outro.barcode = "222".into();
        assert_eq!(melhor_hit(&[a, b, c.clone(), outro], "111"), Some(c));
        assert_eq!(melhor_hit(&[], "111"), None);
    }
}
