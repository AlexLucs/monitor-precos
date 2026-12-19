//! Lojas da API (market-category-group): nomes, grupos e external_code.

use std::collections::HashMap;
use std::time::Instant;

use serde_json::Value;

use crate::constantes::{CAMINHO_LOJAS, PRAZO_LOJAS};
use crate::http::{Cliente, Metodo};

#[derive(Debug, Clone, PartialEq)]
pub struct LojaApi {
    pub id: String,
    pub nome: String,
    pub grupo: String,
    pub distancia: Option<f64>,
    pub ext: Option<String>,
}

/// Localizacao do usuario. Vem de um arquivo local, nunca do repositorio.
#[derive(Debug, Clone, PartialEq)]
pub struct Local {
    pub latitude: f64,
    pub longitude: f64,
    pub codigo_ibge: String,
}

fn texto(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Junta as respostas pelo id da loja: a primeira que traz a loja decide nome, grupo e
/// codigo; a distancia vem da primeira que a tiver.
pub fn juntar_lojas(respostas: &[Value]) -> Vec<LojaApi> {
    let mut vistas: Vec<LojaApi> = Vec::new();
    for resp in respostas {
        let Some(grupos) = resp.as_array() else {
            continue;
        };
        for g in grupos.iter().filter_map(Value::as_object) {
            let Some(mercados) = g.get("markets").and_then(Value::as_array) else {
                continue;
            };
            for mk in mercados.iter().filter_map(Value::as_object) {
                let Some(id) = texto(mk.get("id")).filter(|s| !s.is_empty()) else {
                    continue;
                };
                let distancia = mk.get("distance").and_then(nucleo::valores::num);
                match vistas.iter_mut().find(|l| l.id == id) {
                    Some(l) => {
                        if l.distancia.is_none() {
                            l.distancia = distancia;
                        }
                    }
                    None => vistas.push(LojaApi {
                        nome: texto(mk.get("name"))
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| id.clone()),
                        grupo: texto(g.get("name")).unwrap_or_default(),
                        distancia,
                        ext: texto(mk.get("external_code")),
                        id,
                    }),
                }
            }
        }
    }
    vistas
}

fn formulario(pares: &[(&str, String)]) -> String {
    let esc = |s: &str| {
        let mut o = String::new();
        for b in s.bytes() {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                o.push(b as char);
            } else if b == b' ' {
                o.push('+');
            } else {
                o.push_str(&format!("%{b:02X}"));
            }
        }
        o
    };
    pares
        .iter()
        .map(|(k, v)| format!("{k}={}", esc(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// Lojas da API, com e sem coordenadas (cada lista traz lojas que a outra nao tem).
/// None se as duas falharem.
pub fn lojas_api(cliente: &Cliente, local: &Local, prazo: Instant) -> Option<Vec<LojaApi>> {
    let mut respostas = Vec::new();
    for coords in [true, false] {
        let mut q: Vec<(&str, String)> = Vec::new();
        if coords {
            q.push(("latitude", local.latitude.to_string()));
            q.push(("longitude", local.longitude.to_string()));
        }
        q.push(("city_code", local.codigo_ibge.clone()));
        let caminho = format!("{CAMINHO_LOJAS}?{}", formulario(&q));
        let r = cliente.requisitar(Metodo::Get, &caminho, None, prazo);
        if r.ok
            && let Some(j @ Value::Array(_)) = r.json
        {
            respostas.push(j);
        }
    }
    (!respostas.is_empty()).then(|| juntar_lojas(&respostas))
}

/// Codigo de loja aceito: letras, digitos e hifen (a API usa UUID), ate 64.
pub fn id_loja_valido(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Codigo da loja a partir de um link de produto do site
/// (`mateusmais.com.br/produtos/<loja>/<produto>`) ou do proprio codigo colado.
pub fn loja_do_link(texto: &str) -> Option<String> {
    let t = texto.trim();
    let id = match t.find("/produtos/") {
        Some(i) => t[i + "/produtos/".len()..]
            .split(['/', '?', '#'])
            .next()
            .unwrap_or(""),
        None => t,
    };
    id_loja_valido(id).then(|| id.to_ascii_lowercase())
}

/// Confere uma loja pelo codigo: uma busca de 1 produto nela. A loja existe se a API
/// responder com um produto dela; o nome vem do campo `market_name` do produto.
pub fn loja_por_id(cliente: &Cliente, id: &str, prazo: Instant) -> Result<LojaApi, String> {
    if !id_loja_valido(id) {
        return Err("código de loja inválido".into());
    }
    let params = crate::consulta::params_busca("", id, &[], 1);
    let corpo = serde_json::json!({"facets": crate::constantes::FACETS, "params": params,
        "index": crate::constantes::INDICE_BUSCA, "service": crate::constantes::SERVICO,
        "market_priority": {"market_ids": [id]}});
    let r = cliente.requisitar(
        Metodo::Post,
        crate::constantes::CAMINHO_BUSCA,
        Some(&corpo),
        prazo,
    );
    if !r.ok {
        return Err(format!("a loja não respondeu ({})", r.erro));
    }
    let hits = r
        .json
        .as_ref()
        .and_then(crate::resposta::hits_ou_none)
        .unwrap_or_default();
    let h = hits
        .iter()
        .find(|h| h.get("market_id").and_then(Value::as_str) == Some(id))
        .ok_or("nenhum produto à venda nesta loja; confira o link")?;
    Ok(LojaApi {
        id: id.to_string(),
        nome: texto(h.get("market_name"))
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| id.chars().take(8).collect()),
        grupo: texto(h.get("market_category_name")).unwrap_or_default(),
        distancia: None,
        ext: None,
    })
}

/// {market_id: external_code} das lojas monitoradas, com prazo proprio de 8 s.
pub fn lojas_ext(
    cliente: &Cliente,
    local: &Local,
    monitoradas: &[String],
    prazo: Instant,
) -> Option<HashMap<String, String>> {
    let prazo = prazo.min(Instant::now() + PRAZO_LOJAS);
    let lojas = lojas_api(cliente, local, prazo)?;
    Some(
        lojas
            .into_iter()
            .filter(|l| monitoradas.contains(&l.id))
            .filter_map(|l| l.ext.map(|e| (l.id, e)))
            .collect(),
    )
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn codigo_da_loja_pelo_link() {
        let id = "237a2010-2f46-4424-b5e8-d209aaa8a169";
        assert_eq!(
            loja_do_link(&format!(
                "https://mateusmais.com.br/produtos/{id}/aedab31a?x=1"
            )),
            Some(id.to_string())
        );
        assert_eq!(
            loja_do_link(&format!("  {}  ", id.to_uppercase())),
            Some(id.to_string())
        );
        assert_eq!(
            loja_do_link("https://mateusmais.com.br/produtos/../x"),
            None
        );
        assert_eq!(loja_do_link("mateusmais.com.br"), None);
        assert_eq!(loja_do_link(""), None);
    }

    #[test]
    fn confere_loja_por_um_produto() {
        let base = servidor_local(|_, corpo| {
            let id = corpo["market_priority"]["market_ids"][0]
                .as_str()
                .unwrap_or("");
            if id == "m-ok" {
                R::json(
                    json!({"hits": [{"market_id": "m-ok", "market_name": "Mix Mateus Longe",
                                         "market_category_name": "Supermercados", "barcode": "1"}]}),
                )
            } else {
                R::json(json!({"hits": []}))
            }
        });
        let c = Cliente::novo(&base);
        let prazo = Instant::now() + std::time::Duration::from_secs(5);
        let l = loja_por_id(&c, "m-ok", prazo).expect("loja");
        assert_eq!(l.nome, "Mix Mateus Longe");
        assert_eq!(l.distancia, None);
        assert!(loja_por_id(&c, "m-vazia", prazo).is_err());
        assert!(loja_por_id(&c, "../x", prazo).is_err());
    }
    use crate::servidor_teste::{Resposta as R, servidor_local};
    use serde_json::json;
    use std::time::Duration;

    fn local() -> Local {
        Local {
            latitude: -1.5,
            longitude: -40.25,
            codigo_ibge: "123".into(),
        }
    }

    #[test]
    fn com_e_sem_coordenadas_juntam_pelo_id() {
        let com = json!([{"name": "Mercado", "markets": [
            {"id": "a", "name": "Loja A", "external_code": 350, "distance": 1.5},
            {"id": "b", "name": "Loja B", "external_code": "34"}]}]);
        let sem = json!([{"name": "Food Service", "markets": [
            {"id": "b", "name": "Outro nome", "external_code": "99", "distance": 3.0},
            {"id": "c", "external_code": null}, {"name": "sem id"}, 7]}]);
        let l = juntar_lojas(&[com, sem]);
        assert_eq!(l.len(), 3);
        assert_eq!(
            l[0],
            LojaApi {
                id: "a".into(),
                nome: "Loja A".into(),
                grupo: "Mercado".into(),
                distancia: Some(1.5),
                ext: Some("350".into())
            }
        );
        assert_eq!(
            (
                l[1].nome.as_str(),
                l[1].grupo.as_str(),
                l[1].ext.as_deref(),
                l[1].distancia
            ),
            ("Loja B", "Mercado", Some("34"), Some(3.0))
        );
        assert_eq!((l[2].nome.as_str(), l[2].ext.as_deref()), ("c", None));
    }

    #[test]
    fn pede_com_e_sem_coordenadas_e_filtra_as_monitoradas() {
        let base = servidor_local(|caminho, _| {
            if caminho.contains("latitude=-1.5&longitude=-40.25&city_code=123") {
                R::json(
                    json!([{"name": "Mercado", "markets": [{"id": "a", "name": "A", "external_code": 350}]}]),
                )
            } else {
                assert!(caminho.ends_with("?city_code=123"), "{caminho}");
                R::json(
                    json!([{"name": "Mercado", "markets": [{"id": "b", "name": "B", "external_code": 350}, {"id": "z", "external_code": 1}]}]),
                )
            }
        });
        let c = Cliente::novo(&base);
        let p = Instant::now() + Duration::from_secs(5);
        let ext = lojas_ext(&c, &local(), &["a".into(), "b".into()], p).unwrap();
        assert_eq!(ext.len(), 2);
        assert_eq!(ext["a"], "350");
        // respondeu sem as monitoradas: mapa vazio
        assert!(
            lojas_ext(&c, &local(), &["x".into()], p)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn as_duas_falham_e_none() {
        let base = servidor_local(|_, _| R {
            status: 500,
            ..R::json(json!({}))
        });
        let p = Instant::now() + Duration::from_secs(5);
        assert!(lojas_api(&Cliente::novo(&base), &local(), p).is_none());
    }
}
