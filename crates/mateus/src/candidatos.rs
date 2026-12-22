//! Busca de produtos para adicionar (porta do buscar_candidatos do Python): busca de texto
//! (ou por codigo de barras) em cada loja ativa, agrupada por barcode.

use std::sync::Mutex;
use std::time::Instant;

use nucleo::hit::{Hit, disponivel, medida_hit, preco_por, url_http};
use nucleo::valores::{Medida, centavos, normalizar, palavras};
use serde_json::{Value, json};

use crate::constantes::{CAMINHO_BUSCA, FACETS, INDICE_BUSCA, SERVICO};
use crate::consulta::params_busca;
use crate::fila::{Limitador, Ritmo, Sorteio, despachar};
use crate::http::{Cliente, Metodo};
use crate::resposta::hits_ou_none;

pub const HITS_ADICIONAR: usize = 20;
pub const MAX_CANDIDATOS: usize = 15;

#[derive(Debug, Clone, PartialEq)]
pub struct Candidato {
    pub barcode: String,
    pub nome: String,
    pub medida: Option<Medida>,
    pub granel: bool,
    /// Lojas (market_id) em que aparece.
    pub lojas: Vec<String>,
    /// Precos com estoque, em centavos (granel: por kg).
    pub precos: Vec<i64>,
    pub foto: Option<String>,
    /// Preco em cada loja em que aparece (None = sem estoque), para conferir antes de gravar.
    pub por_loja: Vec<(String, Option<i64>)>,
    /// Tem todas as palavras do termo no nome.
    pub todas: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Busca {
    pub candidatos: Vec<Candidato>,
    pub sem_resposta: usize,
    pub total: usize,
}

fn so_digitos(t: &str) -> bool {
    let t = t.trim();
    t.len() >= 8 && t.bytes().all(|b| b.is_ascii_digit())
}

/// Agrupa as respostas (uma por loja, None = sem resposta) por barcode e ordena:
/// todas as palavras primeiro, depois em mais lojas, depois o nome.
pub fn agrupar(termo: &str, lojas: &[String], respostas: &[Option<Vec<Value>>]) -> Busca {
    let mut cands: Vec<Candidato> = Vec::new();
    for (m, hits) in lojas.iter().zip(respostas) {
        for h in hits.iter().flatten().filter_map(Hit::de_json) {
            if !nucleo::valores::codigo_valido(&h.barcode) {
                continue;
            }
            let i = match cands.iter().position(|c| c.barcode == h.barcode) {
                Some(i) => i,
                None => {
                    cands.push(Candidato {
                        barcode: h.barcode.clone(),
                        nome: h.nome.clone().unwrap_or_else(|| "?".into()),
                        medida: h.medida,
                        granel: false,
                        lojas: vec![],
                        precos: vec![],
                        foto: h.foto.as_deref().and_then(url_http),
                        por_loja: vec![],
                        todas: false,
                    });
                    cands.len() - 1
                }
            };
            let c = &mut cands[i];
            if !c.lojas.contains(m) {
                c.lojas.push(m.clone());
            }
            if h.granel {
                c.granel = true;
            }
            let preco = preco_por(&h).filter(|_| disponivel(&h)).map(|p| {
                centavos(match medida_hit(&h).filter(|_| c.granel) {
                    Some(md) if md.valor > 0.0 => p / md.valor,
                    _ => p,
                })
            });
            if let Some(p) = preco {
                c.precos.push(p);
            }
            if !c.por_loja.iter().any(|(l, _)| l == m) {
                c.por_loja.push((m.clone(), preco));
            }
        }
    }
    let termo_p = palavras(termo);
    for c in &mut cands {
        let nome_p = palavras(&c.nome);
        c.todas = termo_p.iter().all(|w| nome_p.contains(w)) || c.barcode == termo.trim();
    }
    cands.sort_by(|a, b| {
        (!a.todas)
            .cmp(&!b.todas)
            .then(b.lojas.len().cmp(&a.lojas.len()))
            .then(normalizar(&a.nome).cmp(&normalizar(&b.nome)))
    });
    let total = cands.len();
    cands.truncate(MAX_CANDIDATOS);
    Busca {
        candidatos: cands,
        sem_resposta: respostas.iter().filter(|r| r.is_none()).count(),
        total,
    }
}

/// Busca o termo (ou codigo de barras) em cada loja, respeitando a fila (jitter e teto).
pub fn buscar_candidatos(
    cliente: &Cliente,
    termo: &str,
    lojas: &[String],
    prazo: Instant,
) -> Busca {
    let (query, filtros) = if so_digitos(termo) {
        (String::new(), vec![format!("barcode:{}", termo.trim())])
    } else {
        (termo.trim().to_string(), vec![])
    };
    let ritmo = Ritmo::default();
    let respostas = despachar(
        lojas.to_vec(),
        &ritmo,
        &Mutex::new(Limitador::novo(ritmo.max_por_minuto)),
        &mut Sorteio::do_relogio(),
        prazo,
        |m: String| {
            let corpo = json!({"facets": FACETS, "params": params_busca(&query, &m, &filtros, HITS_ADICIONAR),
                               "index": INDICE_BUSCA, "service": SERVICO,
                               "market_priority": {"market_ids": [m]}});
            cliente.requisitar(Metodo::Post, CAMINHO_BUSCA, Some(&corpo), prazo)
        },
    );
    let hits: Vec<Option<Vec<Value>>> = respostas
        .iter()
        .map(|r| {
            r.as_ref()
                .filter(|r| r.ok)
                .and_then(|r| r.json.as_ref())
                .and_then(hits_ou_none)
        })
        .collect();
    agrupar(termo, lojas, &hits)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::servidor_teste::{Resposta as R, servidor_local};
    use std::time::Duration;

    fn h(m: &str, bc: &str, nome: &str, por: f64, est: i64) -> Value {
        json!({"market_id": m, "barcode": bc, "name": nome, "price": por, "sale_price": por,
               "amount_in_stock": est, "measure": 2, "measure_type": "L", "for_sale": true,
               "is_active": true, "small_image": "https://x/f.png"})
    }

    #[test]
    fn agrupa_e_ordena_como_o_python() {
        let lojas = vec!["a".to_string(), "b".to_string()];
        let r = agrupar(
            "coca zero",
            &lojas,
            &[
                Some(vec![
                    h("a", "1", "Coca Cola 2L", 9.0, 5),
                    h("a", "2", "Coca Zero 2L", 10.99, 5),
                ]),
                Some(vec![
                    h("b", "1", "Coca Cola 2L", 9.5, 0),
                    h("b", "3", "Coca Zero Lata", 4.0, 3),
                ]),
            ],
        );
        let nomes: Vec<&str> = r.candidatos.iter().map(|c| c.nome.as_str()).collect();
        // todas as palavras primeiro (Zero 2L, Zero Lata), depois Coca Cola (2 lojas)
        assert_eq!(nomes, ["Coca Zero 2L", "Coca Zero Lata", "Coca Cola 2L"]);
        let cola = &r.candidatos[2];
        assert_eq!(cola.lojas, ["a", "b"]);
        assert_eq!(cola.precos, [900], "sem estoque fica fora dos precos");
        assert_eq!(
            cola.por_loja,
            [("a".to_string(), Some(900)), ("b".to_string(), None)]
        );
        assert_eq!(r.total, 3);
    }

    #[test]
    fn granel_compara_por_kg_e_sem_resposta_conta() {
        let mut g = h("a", "9", "Salmao", 175.82, 5);
        g["is_bulk"] = json!(true);
        g["bulk_portion"] = json!(1600);
        let r = agrupar("salmao", &["a".into(), "b".into()], &[Some(vec![g]), None]);
        assert!(r.candidatos[0].granel);
        assert_eq!(r.candidatos[0].precos, [10989]);
        assert_eq!(r.sem_resposta, 1);
    }

    #[test]
    fn busca_por_codigo_usa_filtro() {
        let base = servidor_local(|_, corpo| {
            let params = corpo["params"].as_str().unwrap_or("").to_string();
            let hits = if params.contains("barcode%3A7894900701517") {
                vec![h("a", "7894900701517", "Coca Zero 2L", 10.99, 5)]
            } else {
                vec![]
            };
            R::json(json!({"hits": hits}))
        });
        let c = Cliente::novo(&base);
        let r = buscar_candidatos(
            &c,
            " 7894900701517 ",
            &["a".to_string()],
            Instant::now() + Duration::from_secs(10),
        );
        assert_eq!(r.candidatos.len(), 1);
        assert!(r.candidatos[0].todas);
    }
}
