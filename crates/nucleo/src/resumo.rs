//! Resumo de um produto entre as lojas: linhas por loja (ou grupo de lojas
//! equivalentes), menor preco, lojas mais baratas, link e campanhas.

use std::collections::HashMap;

use crate::hit::{Campanha, FEED_LINK, Hit, disponivel, link_produto, medida_hit, preco_por};
use crate::valores::{Medida, Unidade, centavos};

/// O que uma loja respondeu para um produto. As tres situacoes nunca se misturam.
// Poucos valores por checagem: o tamanho do Hit nao pesa.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum PorLoja {
    Hit(Hit),
    SemProduto,
    SemResposta,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loja {
    pub id: String,
    pub nome: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Linha {
    pub ids: Vec<String>,
    pub nome: String,
    pub hit: Option<Hit>,
    /// Todas as lojas da linha ficaram sem resposta.
    pub falha: bool,
    pub disp: bool,
    /// "Por" e "de" em centavos; na unidade base quando o resumo compara por unidade.
    pub por: Option<i64>,
    pub de: Option<i64>,
    /// Preco da embalagem/porcao, como no site.
    pub por_emb: Option<i64>,
    pub de_emb: Option<i64>,
    pub medida: Option<Medida>,
    pub sem_medida: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CampanhaAtiva {
    pub campanha: Campanha,
    /// Lojas (market_id) em que vale.
    pub ids: Vec<String>,
    /// Nomes das linhas, juntos por " / ".
    pub loja: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Resumo {
    pub linhas: Vec<Linha>,
    pub menor: Option<i64>,
    /// Indices em `linhas` das mais baratas, na ordem das lojas.
    pub mais_baratas: Vec<usize>,
    pub link: String,
    pub camps: Vec<CampanhaAtiva>,
    /// Campanhas vistas so em loja sem estoque.
    pub camps_fora: Vec<String>,
    pub por_unidade: Option<Unidade>,
    pub medida: Option<Medida>,
    pub foto: Option<String>,
    pub nome_site: Option<String>,
    pub sem_dados: bool,
}

/// Dados que precisam bater para duas lojas virarem uma linha.
type Assinatura = (
    Option<f64>,
    Option<f64>,
    Option<f64>,
    Option<String>,
    Option<Medida>,
);

fn assinatura(h: &Hit) -> Assinatura {
    (
        h.de,
        preco_por(h),
        h.estoque,
        h.campanha.as_ref().map(|c| c.id.clone()),
        medida_hit(h),
    )
}

/// Lojas com o mesmo external_code viram grupo quando nenhum produto mostra divergencia.
/// `dados`: um mapa loja -> resposta por produto.
pub fn grupos_equivalentes(
    lojas: &[Loja],
    ext: &HashMap<String, String>,
    dados: &[&HashMap<String, PorLoja>],
) -> Vec<Vec<String>> {
    let mut por_ext: Vec<(String, Vec<String>)> = Vec::new();
    for l in lojas {
        if let Some(e) = ext.get(&l.id) {
            match por_ext.iter_mut().find(|(k, _)| k == e) {
                Some((_, g)) => g.push(l.id.clone()),
                None => por_ext.push((e.clone(), vec![l.id.clone()])),
            }
        }
    }
    let mut saida = Vec::new();
    for (_, grupo) in por_ext {
        if grupo.len() < 2 {
            continue;
        }
        let ok = dados.iter().all(|por_loja| {
            let vals: Vec<Option<&PorLoja>> = grupo.iter().map(|m| por_loja.get(m)).collect();
            if vals.iter().any(|v| matches!(v, Some(PorLoja::SemResposta))) {
                return true;
            }
            let presentes: Vec<&Hit> = vals
                .iter()
                .filter_map(|v| match v {
                    Some(PorLoja::Hit(h)) => Some(h),
                    _ => None,
                })
                .collect();
            if !presentes.is_empty() && presentes.len() != grupo.len() {
                return false;
            }
            let primeira = presentes.first().map(|h| assinatura(h));
            presentes.iter().all(|h| Some(assinatura(h)) == primeira)
        });
        if ok {
            saida.push(grupo);
        }
    }
    saida
}

/// Uma linha por loja (ou grupo equivalente), na ordem das lojas.
fn montar_linhas(
    lojas: &[Loja],
    por_loja: &HashMap<String, PorLoja>,
    grupos: &[Vec<String>],
) -> Vec<Linha> {
    let nome_de = |id: &str| {
        lojas
            .iter()
            .find(|l| l.id == id)
            .map(|l| l.nome.clone())
            .unwrap_or_default()
    };
    let mut usados: Vec<&str> = Vec::new();
    let mut linhas = Vec::new();
    for l in lojas {
        if usados.contains(&l.id.as_str()) {
            continue;
        }
        let g: Vec<String> = grupos
            .iter()
            .find(|g| g.contains(&l.id))
            .cloned()
            .unwrap_or_else(|| vec![l.id.clone()]);
        for x in &g {
            if let Some(lj) = lojas.iter().find(|lj| &lj.id == x) {
                usados.push(lj.id.as_str());
            }
        }
        let vals: Vec<Option<&PorLoja>> = g.iter().map(|x| por_loja.get(x)).collect();
        let hit = vals.iter().find_map(|v| match v {
            Some(PorLoja::Hit(h)) => Some(h.clone()),
            _ => None,
        });
        let falha = vals.iter().all(|v| matches!(v, Some(PorLoja::SemResposta)));
        let nome = g.iter().map(|x| nome_de(x)).collect::<Vec<_>>().join(" = ");
        linhas.push(Linha {
            ids: g,
            nome,
            hit,
            falha,
            disp: false,
            por: None,
            de: None,
            por_emb: None,
            de_emb: None,
            medida: None,
            sem_medida: false,
        });
    }
    linhas
}

/// Menor preco, lojas, link e campanhas de um produto.
pub fn resumir(
    lojas: &[Loja],
    medida_cfg: Option<Medida>,
    por_loja: &HashMap<String, PorLoja>,
    grupos: &[Vec<String>],
) -> Resumo {
    let mut linhas = montar_linhas(lojas, por_loja, grupos);
    // valores em reais, como no Python, ate a conversao
    let mut por_f: Vec<Option<f64>> = Vec::with_capacity(linhas.len());
    let mut de_f: Vec<Option<f64>> = Vec::with_capacity(linhas.len());
    for ln in linhas.iter_mut() {
        let (p, d) = match &ln.hit {
            Some(h) => {
                ln.disp = disponivel(h) && preco_por(h).is_some();
                ln.medida = medida_hit(h);
                (preco_por(h), h.de)
            }
            None => (None, None),
        };
        ln.por_emb = p.map(centavos);
        ln.de_emb = d.map(centavos);
        por_f.push(p);
        de_f.push(d);
    }

    // comparacao pela unidade base: granel ou medidas diferentes entre as lojas
    let com_hit: Vec<usize> = (0..linhas.len())
        .filter(|&i| linhas[i].hit.is_some())
        .collect();
    let granel = com_hit
        .iter()
        .any(|&i| linhas[i].hit.as_ref().is_some_and(|h| h.granel));
    let mut meds: Vec<(i64, Unidade)> = Vec::new();
    for &i in &com_hit {
        if let Some(m) = linhas[i].medida {
            let chave = ((m.valor * 1e6).round() as i64, m.unidade);
            if !meds.contains(&chave) {
                meds.push(chave);
            }
        }
    }
    let mut unidade = None;
    if granel || meds.len() > 1 {
        let mut unids: Vec<Unidade> = meds.iter().map(|(_, u)| *u).collect();
        unids.sort_by_key(|u| *u as u8);
        unids.dedup();
        if unids.len() == 1 {
            unidade = Some(unids[0]);
        }
    }

    for (i, ln) in linhas.iter_mut().enumerate() {
        match (unidade, ln.hit.is_some()) {
            (Some(u), true) => match ln.medida {
                Some(m) if m.unidade == u => {
                    ln.por = por_f[i].map(|v| centavos(v / m.valor));
                    ln.de = de_f[i].map(|v| centavos(v / m.valor));
                }
                _ => {
                    ln.por = None;
                    ln.de = None;
                    ln.disp = false;
                    ln.sem_medida = true;
                }
            },
            _ => {
                ln.por = ln.por_emb;
                ln.de = ln.de_emb;
            }
        }
    }

    let menor = linhas.iter().filter(|l| l.disp).filter_map(|l| l.por).min();
    let mais_baratas: Vec<usize> = (0..linhas.len())
        .filter(|&i| linhas[i].disp && menor.is_some() && linhas[i].por == menor)
        .collect();

    let mut link = FEED_LINK.to_string();
    if let Some(&i) = mais_baratas.first() {
        let ln = &linhas[i];
        if let Some(h) = &ln.hit {
            let mid = h.market_id.clone().unwrap_or_else(|| ln.ids[0].clone());
            if let Some(oid) = &h.object_id {
                link = link_produto(&mid, oid);
            }
        }
    }

    // campanhas: so contam as lojas com estoque
    let mut camps: Vec<CampanhaAtiva> = Vec::new();
    let mut nomes_linhas: Vec<Vec<String>> = Vec::new();
    let mut camps_fora: Vec<String> = Vec::new();
    for ln in &linhas {
        let Some(c) = ln.hit.as_ref().and_then(|h| h.campanha.clone()) else {
            continue;
        };
        if !ln.disp {
            if !camps_fora.contains(&c.id) {
                camps_fora.push(c.id.clone());
            }
            continue;
        }
        let mut c = c;
        if unidade.is_some()
            && let (Some(u), Some(m)) = (c.unitario, ln.medida)
        {
            c.unitario = Some(u / m.valor);
        }
        let pos = match camps.iter().position(|e| e.campanha.id == c.id) {
            Some(p) => p,
            None => {
                camps.push(CampanhaAtiva {
                    campanha: c,
                    ids: vec![],
                    loja: String::new(),
                });
                nomes_linhas.push(vec![]);
                camps.len() - 1
            }
        };
        for m in &ln.ids {
            if !camps[pos].ids.contains(m) {
                camps[pos].ids.push(m.clone());
            }
        }
        nomes_linhas[pos].push(ln.nome.clone());
    }
    for (c, n) in camps.iter_mut().zip(nomes_linhas) {
        c.loja = n.join(" / ");
    }
    camps_fora.retain(|id| !camps.iter().any(|c| &c.campanha.id == id));

    let referencia = linhas.iter().find_map(|l| l.hit.clone());
    let medida = match unidade {
        Some(u) => Some(Medida {
            valor: 1.0,
            unidade: u,
        }),
        None => referencia.as_ref().and_then(medida_hit),
    }
    .or(medida_cfg);

    let sem_dados = linhas.iter().all(|l| l.falha);
    let posto = |l: &Linha| {
        if l.disp {
            0
        } else if l.hit.is_some() {
            1
        } else if !l.falha {
            2
        } else {
            3
        }
    };
    let mut ordem: Vec<usize> = (0..linhas.len()).collect();
    ordem.sort_by_key(|&i| (posto(&linhas[i]), linhas[i].por.unwrap_or(i64::MAX)));
    let mais_baratas = ordem
        .iter()
        .enumerate()
        .filter(|(_, i)| mais_baratas.contains(i))
        .map(|(nova, _)| nova)
        .collect::<Vec<_>>();
    let linhas: Vec<Linha> = ordem.into_iter().map(|i| linhas[i].clone()).collect();

    Resumo {
        linhas,
        menor,
        mais_baratas,
        link,
        camps,
        camps_fora,
        por_unidade: unidade,
        medida,
        foto: referencia.as_ref().and_then(|h| h.foto.clone()),
        nome_site: referencia.and_then(|h| h.nome),
        sem_dados,
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::hit::testes::{camp_leve6, granel_json, hit, hit_json};
    use serde_json::json;

    fn lojas() -> Vec<Loja> {
        (0..6)
            .map(|i| Loja {
                id: format!("m{i}"),
                nome: format!("Loja {i}"),
            })
            .collect()
    }

    fn h(v: serde_json::Value) -> PorLoja {
        PorLoja::Hit(Hit::de_json(&v).unwrap())
    }

    fn mapa(itens: Vec<(&str, PorLoja)>) -> HashMap<String, PorLoja> {
        itens.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
    }

    fn l2() -> Option<Medida> {
        Some(Medida {
            valor: 2.0,
            unidade: Unidade::L,
        })
    }

    #[test]
    fn menor_com_empate_e_sem_estoque_fora() {
        let pl = mapa(vec![
            ("m0", PorLoja::Hit(hit("m0", 9.0, 5.0))),
            ("m1", PorLoja::Hit(hit("m1", 9.0, 5.0))),
            ("m2", PorLoja::Hit(hit("m2", 8.0, 0.0))),
            ("m3", PorLoja::SemProduto),
            ("m4", PorLoja::SemResposta),
        ]);
        let r = resumir(&lojas(), l2(), &pl, &[]);
        assert_eq!(r.menor, Some(900));
        assert_eq!(r.mais_baratas.len(), 2);
        assert_eq!(r.link, "https://mateusmais.com.br/produtos/m0/o1");
        assert!(!r.sem_dados);
        // ordem: com estoque, com hit, sem o produto, sem resposta
        let ordem: Vec<&str> = r.linhas.iter().map(|l| l.ids[0].as_str()).collect();
        assert_eq!(ordem, vec!["m0", "m1", "m2", "m3", "m5", "m4"]);
    }

    #[test]
    fn medida_zero_ou_negativa_nao_vira_menor() {
        // loja com medida 0 e outra com medida negativa: sem medida, nunca o menor
        let pl = mapa(vec![
            (
                "m0",
                h(hit_json("m0", "111", 10.0, 9.0, 5.0, 2.0, "L", json!({}))),
            ),
            (
                "m1",
                h(hit_json("m1", "111", 10.0, 1.0, 5.0, 0.0, "L", json!({}))),
            ),
            (
                "m2",
                h(hit_json("m2", "111", 10.0, 1.0, 5.0, -1.0, "L", json!({}))),
            ),
            (
                "m3",
                h(hit_json(
                    "m3",
                    "111",
                    10.0,
                    8.0,
                    5.0,
                    1000.0,
                    "ML",
                    json!({}),
                )),
            ),
        ]);
        let r = resumir(&lojas(), l2(), &pl, &[]);
        assert_eq!(r.menor, Some(450));
        assert!(r.linhas.iter().all(|l| l.por.is_none_or(|p| p > 0)));
        assert!(
            r.linhas
                .iter()
                .filter(|l| l.ids[0] == "m1" || l.ids[0] == "m2")
                .all(|l| l.sem_medida && !l.disp)
        );
    }

    #[test]
    fn salmao_porcao_e_kg_comparados_por_kg() {
        let pl = mapa(vec![
            ("m0", h(granel_json("m0", 175.82, 175.82, 1600.0, 10.0))),
            ("m1", h(granel_json("m1", 185.44, 175.82, 1600.0, 8.0))),
            ("m2", PorLoja::SemProduto),
            ("m3", h(granel_json("m3", 187.04, 175.82, 1600.0, 25.0))),
            ("m4", h(granel_json("m4", 190.24, 175.82, 1600.0, 40.0))),
            ("m5", h(granel_json("m5", 109.89, 109.89, 1000.0, 17.0))),
        ]);
        let r = resumir(&lojas(), None, &pl, &[]);
        assert_eq!(r.por_unidade, Some(Unidade::Kg));
        assert_eq!(
            r.medida,
            Some(Medida {
                valor: 1.0,
                unidade: Unidade::Kg
            })
        );
        assert_eq!(r.menor, Some(10989));
        assert_eq!(r.mais_baratas.len(), 5);
        let m1 = r.linhas.iter().find(|l| l.ids == ["m1"]).unwrap();
        assert_eq!(m1.por_emb, Some(17582));
        assert_eq!(m1.de_emb, Some(18544));
        // porcao mais cara mas mais barata por kg ganha
        let pl2 = mapa(vec![
            ("m0", h(granel_json("m0", 175.82, 175.82, 1600.0, 5.0))),
            ("m5", h(granel_json("m5", 115.0, 115.0, 1000.0, 5.0))),
        ]);
        let r2 = resumir(&lojas(), None, &pl2, &[]);
        assert_eq!(r2.menor, Some(10989));
        assert_eq!(r2.linhas[r2.mais_baratas[0]].ids, vec!["m0"]);
    }

    #[test]
    fn medidas_iguais_nao_mudam_a_comparacao() {
        let r = resumir(
            &lojas(),
            l2(),
            &mapa(vec![("m0", PorLoja::Hit(hit("m0", 9.0, 5.0)))]),
            &[],
        );
        assert_eq!(r.por_unidade, None);
        assert_eq!(r.medida, l2());
    }

    #[test]
    fn kg_com_litro_nao_se_compara() {
        let pl = mapa(vec![
            (
                "m0",
                h(hit_json("m0", "111", 10.0, 9.0, 5.0, 2.0, "L", json!({}))),
            ),
            (
                "m1",
                h(hit_json("m1", "111", 10.0, 8.0, 5.0, 1.0, "KG", json!({}))),
            ),
        ]);
        let r = resumir(&lojas(), None, &pl, &[]);
        assert_eq!(r.por_unidade, None);
        assert_eq!(r.menor, Some(800));
    }

    #[test]
    fn medida_diferente_compara_por_litro_e_sem_medida_sai() {
        let pl = mapa(vec![
            (
                "m0",
                h(hit_json("m0", "111", 10.0, 9.0, 5.0, 2.0, "L", json!({}))),
            ),
            (
                "m1",
                h(hit_json(
                    "m1",
                    "111",
                    10.0,
                    5.0,
                    5.0,
                    1000.0,
                    "ML",
                    json!({}),
                )),
            ),
            (
                "m2",
                h(hit_json(
                    "m2",
                    "111",
                    10.0,
                    1.0,
                    5.0,
                    1.0,
                    "porção",
                    json!({}),
                )),
            ),
        ]);
        let r = resumir(&lojas(), None, &pl, &[]);
        assert_eq!(r.por_unidade, Some(Unidade::L));
        assert_eq!(r.menor, Some(450));
        let m2 = r.linhas.iter().find(|l| l.ids == ["m2"]).unwrap();
        assert!(m2.sem_medida && !m2.disp && m2.por.is_none());
    }

    #[test]
    fn sem_dados_quando_todas_sem_resposta() {
        let pl: HashMap<String, PorLoja> = (0..6)
            .map(|i| (format!("m{i}"), PorLoja::SemResposta))
            .collect();
        let r = resumir(&lojas(), l2(), &pl, &[]);
        assert!(r.sem_dados);
        assert_eq!(r.menor, None);
        assert_eq!(r.link, "https://mateusmais.com.br/");
    }

    #[test]
    fn foto_so_http_e_link_escapado() {
        let mut v = hit_json("m0", "111", 10.0, 9.0, 5.0, 2.0, "L", json!({}));
        v["objectID"] = json!("a/b?c");
        v["small_image"] = json!("data:text/html,x");
        let r = resumir(&lojas(), l2(), &mapa(vec![("m0", h(v))]), &[]);
        assert!(r.link.ends_with("/a%2Fb%3Fc"));
        assert_eq!(r.foto, None);
    }

    fn ext() -> HashMap<String, String> {
        [("m1", "350"), ("m5", "350"), ("m0", "34")]
            .into_iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    #[test]
    fn equivalentes_juntam_e_divergencia_separa() {
        let iguais = mapa(vec![
            ("m1", PorLoja::Hit(hit("m1", 9.0, 5.0))),
            ("m5", PorLoja::Hit(hit("m5", 9.0, 5.0))),
        ]);
        assert_eq!(
            grupos_equivalentes(&lojas(), &ext(), &[&iguais]),
            vec![vec!["m1".to_string(), "m5".to_string()]]
        );
        let dif = mapa(vec![
            ("m1", PorLoja::Hit(hit("m1", 9.0, 5.0))),
            ("m5", PorLoja::Hit(hit("m5", 9.0, 9.0))),
        ]);
        assert!(grupos_equivalentes(&lojas(), &ext(), &[&dif]).is_empty());
        let so_um = mapa(vec![
            ("m1", PorLoja::Hit(hit("m1", 9.0, 5.0))),
            ("m5", PorLoja::SemProduto),
        ]);
        assert!(grupos_equivalentes(&lojas(), &ext(), &[&so_um]).is_empty());
        // sem resposta nao impede
        let falha = mapa(vec![
            ("m1", PorLoja::Hit(hit("m1", 9.0, 5.0))),
            ("m5", PorLoja::SemResposta),
        ]);
        assert_eq!(grupos_equivalentes(&lojas(), &ext(), &[&falha]).len(), 1);
        // linha juntada
        let r = resumir(&lojas(), l2(), &iguais, &[vec!["m1".into(), "m5".into()]]);
        assert_eq!(r.linhas[0].nome, "Loja 1 = Loja 5");
    }

    #[test]
    fn porcoes_diferentes_nao_juntam() {
        let e: HashMap<String, String> = [("m0", "350"), ("m5", "350")]
            .into_iter()
            .map(|(a, b)| (a.into(), b.into()))
            .collect();
        let d = mapa(vec![
            ("m0", h(granel_json("m0", 100.0, 100.0, 1600.0, 5.0))),
            ("m5", h(granel_json("m5", 100.0, 100.0, 1000.0, 5.0))),
        ]);
        assert!(grupos_equivalentes(&lojas(), &e, &[&d]).is_empty());
    }

    #[test]
    fn campanha_diferente_separa_e_campanha_so_na_segunda_nao_some() {
        let e: HashMap<String, String> = [("m1", "350"), ("m5", "350")]
            .into_iter()
            .map(|(a, b)| (a.into(), b.into()))
            .collect();
        let so_b = mapa(vec![
            ("m1", PorLoja::Hit(hit("m1", 9.0, 5.0))),
            (
                "m5",
                h(hit_json(
                    "m5",
                    "111",
                    10.0,
                    9.0,
                    5.0,
                    2.0,
                    "L",
                    json!({"id": "c9", "title": "So B"}),
                )),
            ),
        ]);
        assert!(grupos_equivalentes(&lojas(), &e, &[&so_b]).is_empty());
        let r = resumir(&lojas(), l2(), &so_b, &[]);
        assert_eq!(r.camps.len(), 1);
        assert_eq!(r.camps[0].ids, vec!["m5"]);
        let iguais = mapa(vec![
            (
                "m1",
                h(hit_json(
                    "m1",
                    "111",
                    10.0,
                    9.0,
                    5.0,
                    2.0,
                    "L",
                    camp_leve6(),
                )),
            ),
            (
                "m5",
                h(hit_json(
                    "m5",
                    "111",
                    10.0,
                    9.0,
                    5.0,
                    2.0,
                    "L",
                    camp_leve6(),
                )),
            ),
        ]);
        let g = grupos_equivalentes(&lojas(), &e, &[&iguais]);
        assert_eq!(g, vec![vec!["m1".to_string(), "m5".to_string()]]);
        let r = resumir(&lojas(), l2(), &iguais, &g);
        assert_eq!(r.camps[0].ids, vec!["m1", "m5"]);
    }

    #[test]
    fn campanha_em_loja_sem_estoque_fica_fora() {
        let pl = mapa(vec![
            ("m0", PorLoja::Hit(hit("m0", 9.0, 5.0))),
            (
                "m1",
                h(hit_json(
                    "m1",
                    "111",
                    10.0,
                    9.0,
                    0.0,
                    2.0,
                    "L",
                    camp_leve6(),
                )),
            ),
        ]);
        let r = resumir(&lojas(), l2(), &pl, &[]);
        assert!(r.camps.is_empty());
        assert_eq!(r.camps_fora, vec!["c1"]);
    }
}
