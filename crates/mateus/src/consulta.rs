//! Consulta de precos por codigo de barras, em tres etapas (como no Python):
//! 1. agrupada: um POST por bloco de ate 20 codigos, com uma sub-busca por loja;
//! 2. agrupada de novo, so as lojas sem resposta;
//! 3. uma a uma, o que ainda faltar ou o que veio suspeito.
//!
//! Todos os POSTs passam pela fila (limite, jitter, teto por minuto).

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::Instant;

use nucleo::hit::Hit;
use nucleo::valores::escapar;
use serde_json::{Value, json};

use crate::constantes::{
    CAMINHO_BUSCA, CAMINHO_LOTE, FACETS, HITS_CODIGO, INDICE_BUSCA, INDICE_LOTE, MAX_CODIGOS_GRUPO,
    SERVICO,
};
use crate::fila::{Limitador, Ritmo, Sorteio, despachar};
use crate::http::{Cliente, Metodo};
use crate::resposta::hits_ou_none;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pedido {
    pub market_id: String,
    pub barcode: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ResultadoLoja {
    /// Hits do codigo pedido nessa loja (vazio = sem o produto).
    Hits(Vec<Hit>),
    SemResposta,
}

/// O que aconteceu na consulta, para a saida e o diagnostico.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Etapas {
    pub modos: Vec<&'static str>,
    pub repetidas: usize,
    pub pedidos: usize,
    pub erros: usize,
}

/// Parametros de busca, no formato do params_busca do Python. `filtros`: ligados por OU.
pub fn params_busca(query: &str, market_id: &str, filtros: &[String], hits: usize) -> String {
    let mut f = vec![
        vec![format!("market_id:{market_id}")],
        vec!["for_sale:true".to_string()],
    ];
    if !filtros.is_empty() {
        f.push(filtros.to_vec());
    }
    let ff = serde_json::to_string(&f).unwrap_or_default();
    format!(
        "page=0&hitsPerPage={hits}&clickAnalytics=true&facetFilters={}&query={}",
        escapar(&ff),
        escapar(query)
    )
}

/// Resposta agrupada aceita: sem chegar ao limite de hits (poderia estar cortada) e so
/// com o que foi pedido.
fn confiavel(codigos: &[&str], loja: &str, hits: &[Value]) -> bool {
    let limite = codigos.len() * HITS_CODIGO;
    if codigos.len() > 1 && hits.len() >= limite {
        return false;
    }
    hits.iter().all(|h| {
        let bc = h.get("barcode").map(|b| match b {
            Value::String(s) => s.clone(),
            outro => outro.to_string(),
        });
        let mid = h.get("market_id").and_then(Value::as_str);
        bc.is_some_and(|b| codigos.contains(&b.as_str())) && mid.is_none_or(|m| m == loja)
    })
}

/// Um grupo da etapa agrupada: bloco de codigos numa loja e os indices em `pedidos`.
struct Grupo {
    bloco: usize,
    loja: String,
    indices: Vec<usize>,
}

fn hits_do_codigo(hits: &[Value], bc: &str) -> Vec<Hit> {
    hits.iter()
        .filter_map(Hit::de_json)
        .filter(|h| h.barcode == bc)
        .collect()
}

pub fn por_codigo(
    cliente: &Cliente,
    lojas: &[String],
    pedidos: &[Pedido],
    ritmo: &Ritmo,
    sorteio: &mut Sorteio,
    prazo: Instant,
) -> (Vec<ResultadoLoja>, Etapas) {
    let mut saida: Vec<Option<ResultadoLoja>> = vec![None; pedidos.len()];
    let mut et = Etapas::default();
    // um teto por minuto para a consulta inteira, com as repeticoes
    let limitador = Mutex::new(Limitador::novo(ritmo.max_por_minuto));
    // posicao de cada codigo na ordem em que aparece (define o bloco de 20)
    let mut posicao: HashMap<&str, usize> = HashMap::new();
    for p in pedidos {
        let n = posicao.len();
        posicao.entry(p.barcode.as_str()).or_insert(n);
    }
    let bloco_de = |bc: &str| posicao.get(bc).copied().unwrap_or(0) / MAX_CODIGOS_GRUPO;
    let mut grupos: Vec<Grupo> = Vec::new();
    let mut grupo_de: HashMap<(usize, &str), usize> = HashMap::new();
    for (i, p) in pedidos.iter().enumerate() {
        let b = bloco_de(&p.barcode);
        match grupo_de.get(&(b, p.market_id.as_str())) {
            Some(&g) => grupos[g].indices.push(i),
            None => {
                grupo_de.insert((b, p.market_id.as_str()), grupos.len());
                grupos.push(Grupo {
                    bloco: b,
                    loja: p.market_id.clone(),
                    indices: vec![i],
                });
            }
        }
    }

    let mut uma_a_uma: Vec<usize> = Vec::new();
    for etapa in ["agrupado", "repetido"] {
        if grupos.is_empty() || Instant::now() >= prazo {
            break;
        }
        et.modos.push(etapa);
        if etapa == "repetido" {
            et.repetidas += grupos.len();
        }
        // um POST por bloco, com uma sub-busca por loja
        let mut blocos: Vec<usize> = Vec::new();
        for g in &grupos {
            if !blocos.contains(&g.bloco) {
                blocos.push(g.bloco);
            }
        }
        let tarefas: Vec<Vec<usize>> = blocos
            .iter()
            .map(|b| {
                (0..grupos.len())
                    .filter(|&i| grupos[i].bloco == *b)
                    .collect()
            })
            .collect();
        let respostas = despachar(
            tarefas.clone(),
            ritmo,
            &limitador,
            sorteio,
            prazo,
            |gi: Vec<usize>| {
                let requests: Vec<Value> = gi
                .iter()
                .enumerate()
                .map(|(k, &i)| {
                    let g = &grupos[i];
                    let filtros: Vec<String> = g.indices.iter().map(|&x| format!("barcode:{}", pedidos[x].barcode)).collect();
                    json!({"title": k.to_string(), "indexName": INDICE_LOTE,
                           "params": params_busca("", &g.loja, &filtros, HITS_CODIGO * g.indices.len())})
                })
                .collect();
                let corpo = json!({"requests": requests, "market_priority": {"market_ids": lojas}, "service": SERVICO});
                cliente.requisitar(Metodo::Post, CAMINHO_LOTE, Some(&corpo), prazo)
            },
        );
        let mut resolvidos: HashSet<usize> = HashSet::new();
        for (gi, r) in tarefas.iter().zip(respostas) {
            et.pedidos += 1;
            let Some(r) = r else {
                et.erros += 1;
                continue;
            };
            if !r.ok {
                et.erros += 1;
            }
            let resultados = r
                .json
                .as_ref()
                .filter(|_| r.ok)
                .and_then(|j| j.get("results"))
                .and_then(Value::as_array)
                .filter(|l| l.len() == gi.len());
            let Some(resultados) = resultados else {
                continue;
            };
            for (&i, res) in gi.iter().zip(resultados) {
                let Some(hits) = hits_ou_none(res) else {
                    continue;
                };
                resolvidos.insert(i);
                let g = &grupos[i];
                let cods: Vec<&str> = g
                    .indices
                    .iter()
                    .map(|&x| pedidos[x].barcode.as_str())
                    .collect();
                if confiavel(&cods, &g.loja, &hits) {
                    for &x in &g.indices {
                        saida[x] = Some(ResultadoLoja::Hits(hits_do_codigo(
                            &hits,
                            &pedidos[x].barcode,
                        )));
                    }
                } else {
                    uma_a_uma.extend(&g.indices);
                }
            }
        }
        let mut k = 0;
        grupos.retain(|_| {
            let fica = !resolvidos.contains(&k);
            k += 1;
            fica
        });
    }
    uma_a_uma.extend(grupos.iter().flat_map(|g| g.indices.iter().copied()));
    uma_a_uma.sort_unstable();
    if !uma_a_uma.is_empty() && Instant::now() < prazo {
        et.modos.push("individual");
        et.repetidas += uma_a_uma.len();
        let respostas = despachar(
            uma_a_uma.clone(),
            ritmo,
            &limitador,
            sorteio,
            prazo,
            |x: usize| {
                let p = &pedidos[x];
                let filtros = vec![format!("barcode:{}", p.barcode)];
                let corpo = json!({"facets": FACETS, "params": params_busca("", &p.market_id, &filtros, HITS_CODIGO),
                               "index": INDICE_BUSCA, "service": SERVICO,
                               "market_priority": {"market_ids": [p.market_id]}});
                cliente.requisitar(Metodo::Post, CAMINHO_BUSCA, Some(&corpo), prazo)
            },
        );
        for (&x, r) in uma_a_uma.iter().zip(respostas) {
            et.pedidos += 1;
            let Some(r) = r.filter(|r| r.ok) else {
                et.erros += 1;
                continue;
            };
            if let Some(hits) = r.json.as_ref().and_then(hits_ou_none) {
                saida[x] = Some(ResultadoLoja::Hits(hits_do_codigo(
                    &hits,
                    &pedidos[x].barcode,
                )));
            }
        }
    }
    let saida = saida
        .into_iter()
        .map(|r| r.unwrap_or(ResultadoLoja::SemResposta))
        .collect();
    (saida, et)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::servidor_teste::{Resposta as R, servidor_local};
    use std::sync::Arc;
    use std::time::Duration;

    fn lojas() -> Vec<String> {
        (0..6).map(|i| format!("m{i}")).collect()
    }

    fn hit(m: &str, bc: &str) -> Value {
        json!({"market_id": m, "barcode": bc, "price": 10.0, "sale_price": 9.0, "amount_in_stock": 5,
               "for_sale": true, "is_active": true, "objectID": "o1", "campaignsData": {}})
    }

    fn decodificar(s: &str) -> String {
        let b = s.as_bytes();
        let mut saida = Vec::new();
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'%' && i + 2 < b.len() {
                saida.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap());
                i += 3;
            } else {
                saida.push(b[i]);
                i += 1;
            }
        }
        String::from_utf8(saida).unwrap()
    }

    /// (loja, codigos, hits) de uma sub-busca.
    fn pedido_de(params: &str) -> (String, Vec<String>, usize) {
        let mut ff = String::new();
        let mut n = 0;
        for par in params.split('&') {
            let (k, v) = par.split_once('=').unwrap();
            match k {
                "facetFilters" => ff = decodificar(v),
                "hitsPerPage" => n = v.parse().unwrap(),
                _ => {}
            }
        }
        let f: Vec<Vec<String>> = serde_json::from_str(&ff).unwrap();
        let m = f[0][0].split_once(':').unwrap().1.to_string();
        let bcs = f[2]
            .iter()
            .map(|x| x.split_once(':').unwrap().1.to_string())
            .collect();
        (m, bcs, n)
    }

    fn itens_de(n: usize) -> Vec<Pedido> {
        (0..n)
            .flat_map(|i| {
                lojas().into_iter().map(move |m| Pedido {
                    market_id: m,
                    barcode: format!("{i:03}"),
                })
            })
            .collect()
    }

    fn conferir(pedidos: &[Pedido], saida: &[ResultadoLoja]) {
        for (p, r) in pedidos.iter().zip(saida) {
            match r {
                ResultadoLoja::Hits(h) => {
                    assert_eq!(h.len(), 1, "{p:?}");
                    assert_eq!(
                        (h[0].market_id.as_deref(), h[0].barcode.as_str()),
                        (Some(p.market_id.as_str()), p.barcode.as_str())
                    );
                }
                ResultadoLoja::SemResposta => panic!("sem resposta: {p:?}"),
            }
        }
    }

    fn rapido() -> Ritmo {
        Ritmo {
            max_simultaneos: 4,
            jitter_max: Duration::from_millis(2),
            max_por_minuto: 1000,
        }
    }

    fn prazo() -> Instant {
        Instant::now() + Duration::from_secs(10)
    }

    #[test]
    fn params_no_formato_do_python() {
        let p = params_busca("", "m0", &["barcode:1".into(), "barcode:2".into()], 10);
        assert_eq!(
            p,
            "page=0&hitsPerPage=10&clickAnalytics=true&facetFilters=%5B%5B%22market_id%3Am0%22%5D%2C%5B%22for_sale%3Atrue%22%5D%2C%5B%22barcode%3A1%22%2C%22barcode%3A2%22%5D%5D&query="
        );
    }

    #[test]
    fn agrupada_45_produtos_em_3_blocos_e_ausente_e_vazio() {
        let tamanhos = Arc::new(Mutex::new(Vec::new()));
        let t2 = tamanhos.clone();
        let base = servidor_local(move |caminho, corpo| {
            assert!(caminho.ends_with("/queries"));
            let subs: Vec<_> = corpo["requests"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| pedido_de(r["params"].as_str().unwrap()))
                .collect();
            t2.lock()
                .unwrap()
                .push(subs.iter().map(|(_, b, _)| b.len()).collect::<Vec<_>>());
            R::json(
                json!({"results": subs.iter().map(|(m, bcs, _)| json!({"hits": bcs.iter().filter(|b| *b != "007").map(|b| hit(m, b)).collect::<Vec<_>>()})).collect::<Vec<_>>()}),
            )
        });
        let itens = itens_de(45);
        let (saida, et) = por_codigo(
            &Cliente::novo(&base),
            &lojas(),
            &itens,
            &rapido(),
            &mut Sorteio(1),
            prazo(),
        );
        for (p, r) in itens.iter().zip(&saida) {
            if p.barcode == "007" {
                assert_eq!(r, &ResultadoLoja::Hits(vec![]));
            }
        }
        let com: Vec<(Pedido, ResultadoLoja)> = itens
            .into_iter()
            .zip(saida)
            .filter(|(p, _)| p.barcode != "007")
            .collect();
        let (p, r): (Vec<_>, Vec<_>) = com.into_iter().unzip();
        conferir(&p, &r);
        assert_eq!(et.modos, vec!["agrupado"]);
        assert_eq!((et.pedidos, et.repetidas), (3, 0));
        let mut t = tamanhos.lock().unwrap().clone();
        t.sort();
        assert_eq!(t, vec![vec![5; 6], vec![20; 6], vec![20; 6]]);
    }

    #[test]
    fn so_a_loja_que_falhou_e_repetida_e_depois_uma_a_uma() {
        for (falhas_seguidas, modos, rep) in [
            (1, vec!["agrupado", "repetido"], 1),
            (9, vec!["agrupado", "repetido", "individual"], 21),
        ] {
            let lotes = Arc::new(Mutex::new(Vec::<Vec<String>>::new()));
            let l2 = lotes.clone();
            let base = servidor_local(move |caminho, corpo| {
                if caminho.ends_with("/queries") {
                    let subs: Vec<_> = corpo["requests"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|r| pedido_de(r["params"].as_str().unwrap()))
                        .collect();
                    let mut l = l2.lock().unwrap();
                    l.push(subs.iter().map(|(m, _, _)| m.clone()).collect());
                    let ruim = (l.len() <= falhas_seguidas).then_some("m2");
                    return R::json(
                        json!({"results": subs.iter().map(|(m, bcs, _)| if Some(m.as_str()) == ruim { json!({"message": "erro"}) } else { json!({"hits": bcs.iter().map(|b| hit(m, b)).collect::<Vec<_>>()}) }).collect::<Vec<_>>()}),
                    );
                }
                let (m, bcs, _) = pedido_de(corpo["params"].as_str().unwrap());
                R::json(json!({"hits": bcs.iter().map(|b| hit(&m, b)).collect::<Vec<_>>()}))
            });
            let itens = itens_de(20);
            let (saida, et) = por_codigo(
                &Cliente::novo(&base),
                &lojas(),
                &itens,
                &rapido(),
                &mut Sorteio(5),
                prazo(),
            );
            conferir(&itens, &saida);
            assert_eq!((et.modos, et.repetidas), (modos, rep));
            assert_eq!(
                *lotes.lock().unwrap(),
                vec![lojas(), vec!["m2".to_string()]]
            );
        }
    }

    #[test]
    fn resposta_cortada_ou_com_intruso_vai_uma_a_uma() {
        for tipo in ["cortada", "intruso"] {
            let base = servidor_local(move |caminho, corpo| {
                if !caminho.ends_with("/queries") {
                    let (m, bcs, _) = pedido_de(corpo["params"].as_str().unwrap());
                    return R::json(
                        json!({"hits": bcs.iter().map(|b| hit(&m, b)).collect::<Vec<_>>()}),
                    );
                }
                let saida: Vec<Value> = corpo["requests"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|r| {
                        let (m, bcs, n) = pedido_de(r["params"].as_str().unwrap());
                        let mut hits: Vec<Value> = bcs.iter().map(|b| hit(&m, b)).collect();
                        if m == "m1" {
                            if tipo == "cortada" {
                                hits = vec![hit(&m, &bcs[0]); n]
                            } else {
                                hits.push(hit(&m, "999"))
                            }
                        }
                        json!({"hits": hits})
                    })
                    .collect();
                R::json(json!({"results": saida}))
            });
            let itens = itens_de(3);
            let (saida, et) = por_codigo(
                &Cliente::novo(&base),
                &lojas(),
                &itens,
                &rapido(),
                &mut Sorteio(9),
                prazo(),
            );
            conferir(&itens, &saida);
            assert_eq!(
                (et.modos, et.repetidas),
                (vec!["agrupado", "individual"], 3),
                "{tipo}"
            );
        }
    }

    #[test]
    fn sem_resposta_de_ninguem_e_sem_resposta() {
        let base = servidor_local(|_, _| R {
            status: 500,
            ..R::json(json!({"message": "x"}))
        });
        let itens = itens_de(2);
        let (saida, et) = por_codigo(
            &Cliente::novo(&base),
            &lojas(),
            &itens,
            &rapido(),
            &mut Sorteio(2),
            prazo(),
        );
        assert!(saida.iter().all(|r| *r == ResultadoLoja::SemResposta));
        assert!(et.erros > 0);
    }
}
