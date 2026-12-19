//! Lojas da API (market-category-group): nomes, grupos e external_code.

use std::collections::HashMap;
use std::time::Instant;

use serde_json::Value;

use crate::constantes::{CAMINHO_LOJAS, CAMINHO_POR_ESTADO, PRAZO_LOJAS};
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

/// Loja da lista completa do site (por estado e cidade).
#[derive(Debug, Clone, PartialEq)]
pub struct LojaCatalogo {
    pub id: String,
    pub nome: String,
    pub ext: Option<String>,
    pub endereco: String,
    pub uf: String,
    pub cidade: String,
}

/// Le a resposta de `market/by_states/`: [{uf, cities: [{name, markets: [{id, name,
/// external_code, address}]}]}]. Ignora o que nao tiver codigo valido; sem repetir lojas.
pub fn ler_catalogo(v: &Value) -> Vec<LojaCatalogo> {
    let mut saida: Vec<LojaCatalogo> = Vec::new();
    let mut vistos = std::collections::HashSet::new();
    for est in v.as_array().into_iter().flatten() {
        let uf = texto(est.get("uf")).unwrap_or_default();
        for cid in est
            .get("cities")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let cidade = texto(cid.get("name")).unwrap_or_default();
            for m in cid
                .get("markets")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let Some(id) = texto(m.get("id")).filter(|i| id_loja_valido(i)) else {
                    continue;
                };
                if !vistos.insert(id.clone()) {
                    continue;
                }
                saida.push(LojaCatalogo {
                    nome: texto(m.get("name"))
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| id.clone()),
                    ext: texto(m.get("external_code")).filter(|s| !s.is_empty()),
                    endereco: texto(m.get("address")).unwrap_or_default(),
                    uf: uf.clone(),
                    cidade: cidade.clone(),
                    id,
                });
            }
        }
    }
    saida
}

/// Lista completa de lojas do site (a mesma da tela "Selecione sua cidade").
pub fn catalogo(cliente: &Cliente, prazo: Instant) -> Result<Vec<LojaCatalogo>, String> {
    let r = cliente.requisitar(Metodo::Get, CAMINHO_POR_ESTADO, None, prazo);
    let lista = r
        .json
        .as_ref()
        .filter(|_| r.ok)
        .map(ler_catalogo)
        .ok_or_else(|| format!("a lista de lojas não respondeu ({})", r.erro))?;
    if lista.is_empty() {
        return Err("a lista de lojas veio vazia; tente de novo".into());
    }
    Ok(lista)
}

/// Loja de mercado (o que tem preco de supermercado): tira Eletro, Farma, Mais Fraldas,
/// Automotivo, Encomendas e Almoxarifado, pelo nome.
pub fn e_mercado(nome: &str) -> bool {
    let n = nucleo::valores::normalizar(nome);
    ![
        "eletro",
        "farma",
        "mais fraldas",
        "automotivo",
        "encomendas",
        "almoxarifado",
    ]
    .iter()
    .any(|x| n.contains(x))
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
    fn le_lista_por_estado_e_separa_mercados() {
        let v = json!([
            {"uf": "MA", "cities": [
                {"name": "Cidade A", "markets": [
                    {"id": "a-1", "name": "Mix Mateus Centro", "external_code": "10", "address": "Rua 1"},
                    {"id": "a-2", "name": "Eletro Mateus Centro - Retirada", "external_code": "11"},
                    {"id": "../x", "name": "Ruim"}
                ]},
                {"name": "Cidade B", "markets": [
                    {"id": "a-1", "name": "Repetida"},
                    {"id": "b-1", "name": "Mateus Farma"}
                ]}
            ]},
            {"uf": "PA", "cities": "lixo"}
        ]);
        let l = ler_catalogo(&v);
        assert_eq!(l.len(), 3);
        assert_eq!(
            (
                l[0].uf.as_str(),
                l[0].cidade.as_str(),
                l[0].ext.as_deref(),
                l[0].endereco.as_str()
            ),
            ("MA", "Cidade A", Some("10"), "Rua 1")
        );
        let mercados: Vec<&str> = l
            .iter()
            .filter(|x| e_mercado(&x.nome))
            .map(|x| x.id.as_str())
            .collect();
        assert_eq!(mercados, ["a-1"]);
        assert!(ler_catalogo(&json!({"x": 1})).is_empty());
    }

    #[test]
    fn catalogo_pela_api() {
        let base = servidor_local(|caminho, _| {
            if caminho == CAMINHO_POR_ESTADO {
                R::json(
                    json!([{"uf": "MA", "cities": [{"name": "C", "markets": [{"id": "m1", "name": "Loja"}]}]}]),
                )
            } else {
                R::json(json!([]))
            }
        });
        let c = Cliente::novo(&base);
        let prazo = Instant::now() + std::time::Duration::from_secs(5);
        assert_eq!(catalogo(&c, prazo).expect("lista")[0].nome, "Loja");
        let vazio = servidor_local(|_, _| R::json(json!([])));
        assert!(catalogo(&Cliente::novo(&vazio), prazo).is_err());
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
