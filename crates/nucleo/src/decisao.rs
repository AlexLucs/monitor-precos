//! Decisao de aviso de um produto, a partir do resumo e do estado anterior
//! (o "publicado" do Python). Sem historico nem feed.

use std::collections::HashMap;

use crate::resumo::Resumo;
use crate::valores::Unidade;

pub const CHECAGENS_PARA_SUMIDO: u32 = 3;
pub const ESTREIA_ESPERA: u32 = 3;

/// Em que base os precos de uma checagem foram comparados.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Base {
    /// Preco da embalagem (todas as lojas vendem a mesma medida).
    Embalagem,
    /// Preco por L, kg ou un (granel ou medidas diferentes entre as lojas).
    Por(Unidade),
}

impl From<Option<Unidade>> for Base {
    fn from(u: Option<Unidade>) -> Base {
        u.map_or(Base::Embalagem, Base::Por)
    }
}

/// Estado de um produto entre checagens (espelha publicado[barcode] do Python).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EstadoProduto {
    /// None = nenhuma checagem aceita ainda; Some(None) = avisado como sumido.
    pub menor: Option<Option<i64>>,
    /// Ultimo preco (centavos, unidade de comparacao) por loja, do ultimo aviso.
    pub precos: HashMap<String, i64>,
    pub camps: Vec<String>,
    /// Lojas da ultima checagem aceita (ordenadas).
    pub lojas: Option<Vec<String>>,
    pub sumido: u32,
    pub aviso_sumido: bool,
    pub espera: u32,
    /// Base em que `menor` e `precos` foram comparados; None = gravado antes da 0.5.3.
    pub base: Option<Base>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motivo {
    Novo,
    Mudou,
    Igual,
    Sumido,
    AvisoSumido,
    SemDados,
    Estreia,
    Parcial,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TipoAviso {
    /// Menor preco novo (alta e queda sao o mesmo tipo).
    Preco {
        anterior: Option<i64>,
        novo: i64,
    },
    CampanhaNova {
        titulos: Vec<String>,
    },
    /// Sem estoque em todas as lojas por CHECAGENS_PARA_SUMIDO checagens.
    Sumido {
        checagens: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decisao {
    pub motivo: Motivo,
    pub avisos: Vec<TipoAviso>,
    pub abaixo_do_alvo: bool,
    pub nota: Option<String>,
}

/// Lojas ativas desta checagem: ids na ordem da configuracao e nomes de todas as
/// lojas conhecidas (inclusive pausadas), para as notas.
pub struct Contexto<'a> {
    pub ids_lojas: &'a [String],
    pub nomes: &'a HashMap<String, String>,
}

fn nome_loja(ctx: &Contexto<'_>, id: &str) -> String {
    ctx.nomes
        .get(id)
        .cloned()
        .unwrap_or_else(|| id.chars().take(8).collect())
}

/// Texto da mudanca no conjunto de lojas monitoradas desde a checagem anterior.
fn nota_lojas(ctx: &Contexto<'_>, antes: &[String], agora: &[String]) -> String {
    let entrou = agora
        .iter()
        .filter(|m| !antes.contains(m))
        .map(|m| format!("+ {}", nome_loja(ctx, m)));
    let saiu = antes
        .iter()
        .filter(|m| !agora.contains(m))
        .map(|m| format!("− {}", nome_loja(ctx, m)));
    let partes: Vec<String> = entrou.chain(saiu).collect();
    format!(
        "Lojas monitoradas alteradas desde a checagem anterior: {}. O menor preço pode ter mudado por isso.",
        partes.join("; ")
    )
}

/// Nota da estreia publicada depois da espera, ainda com loja sem resposta.
fn nota_sem_resposta(ctx: &Contexto<'_>, falhas: &[String]) -> String {
    let nomes: Vec<String> = ctx
        .ids_lojas
        .iter()
        .filter(|m| falhas.contains(m))
        .map(|m| nome_loja(ctx, m))
        .collect();
    let qtd = if nomes.len() == 1 {
        "1 loja".to_string()
    } else {
        format!("{} lojas", nomes.len())
    };
    format!(
        "{qtd} sem resposta: {}. O menor preço pode ser outro.",
        nomes.join(", ")
    )
}

/// Com lojas sem resposta, so uma queda e confiavel. Suspeito: produto "sumido" ou
/// aumento quando alguma loja que falhou tinha preco menor que o novo minimo.
fn parcial_suspeito(est: &EstadoProduto, menor: Option<i64>, falhas: &[String]) -> bool {
    let Some(menor) = menor else {
        return true;
    };
    match est.menor.flatten() {
        None => false,
        Some(anterior) if menor <= anterior => false,
        Some(_) => falhas
            .iter()
            .any(|m| est.precos.get(m).is_some_and(|p| *p < menor)),
    }
}

/// Atualiza o estado de um produto e decide o que vira aviso, na ordem do processar_produto do Python.
pub fn processar(
    estado: &mut EstadoProduto,
    resumo: &Resumo,
    alvo: Option<i64>,
    ctx: &Contexto<'_>,
) -> Decisao {
    let mut decisao = Decisao {
        motivo: Motivo::Igual,
        avisos: vec![],
        abaixo_do_alvo: false,
        nota: None,
    };
    if resumo.sem_dados {
        decisao.motivo = Motivo::SemDados;
        return decisao;
    }
    let mut lojas_agora: Vec<String> = ctx.ids_lojas.to_vec();
    lojas_agora.sort();
    let menor = resumo.menor;
    let falhas: Vec<String> = resumo
        .linhas
        .iter()
        .filter(|l| l.falha)
        .flat_map(|l| l.ids.iter().cloned())
        .collect();
    let estreia = estado.menor.is_none() && estado.lojas.is_none();
    if estreia && !falhas.is_empty() {
        estado.espera += 1;
        if estado.espera <= ESTREIA_ESPERA {
            decisao.motivo = Motivo::Estreia;
            return decisao;
        }
    }
    if !falhas.is_empty() && parcial_suspeito(estado, menor, &falhas) {
        decisao.motivo = Motivo::Parcial;
        return decisao;
    }
    estado.espera = 0;

    let mut ativas: Vec<String> = resumo.camps.iter().map(|c| c.campanha.id.clone()).collect();
    let anteriores = estado.camps.clone();
    let novas: Vec<String> = ativas
        .iter()
        .filter(|c| !anteriores.contains(c))
        .cloned()
        .collect();
    for c in &anteriores {
        if resumo.camps_fora.contains(c) && !ativas.contains(c) {
            ativas.push(c.clone());
        }
    }
    if !falhas.is_empty() {
        for c in &anteriores {
            if !ativas.contains(c) {
                ativas.push(c.clone());
            }
        }
    }

    match menor {
        None => {
            estado.sumido += 1;
            decisao.motivo = Motivo::Sumido;
            if estado.sumido >= CHECAGENS_PARA_SUMIDO && !estado.aviso_sumido {
                estado.aviso_sumido = true;
                estado.menor = Some(None);
                decisao.avisos.push(TipoAviso::Sumido {
                    checagens: estado.sumido,
                });
                decisao.motivo = Motivo::AvisoSumido;
            }
        }
        Some(menor) => {
            estado.sumido = 0;
            estado.aviso_sumido = false;
            decisao.abaixo_do_alvo = alvo.is_some_and(|a| menor < a);
            let anterior = estado.menor.flatten();
            // uma loja com outra medida entrou ou saiu: 4,50/L e 9,00 a embalagem podem ser
            // o mesmo preco. Troca a referencia sem avisar (diferente do Python).
            let base = Base::from(resumo.por_unidade);
            let outra_base = anterior.is_some() && estado.base.is_some_and(|b| b != base);
            let preco_mudou = anterior != Some(menor) && !outra_base;
            if preco_mudou || outra_base || !novas.is_empty() {
                if preco_mudou {
                    decisao.avisos.push(TipoAviso::Preco {
                        anterior,
                        novo: menor,
                    });
                }
                if !novas.is_empty() {
                    let titulos = resumo
                        .camps
                        .iter()
                        .filter(|c| novas.contains(&c.campanha.id))
                        .map(|c| c.campanha.titulo.clone())
                        .collect();
                    decisao.avisos.push(TipoAviso::CampanhaNova { titulos });
                }
                if let Some(antes) = &estado.lojas
                    && antes != &lojas_agora
                {
                    decisao.nota = Some(nota_lojas(ctx, antes, &lojas_agora));
                }
                if estreia && !falhas.is_empty() {
                    decisao.nota = Some(nota_sem_resposta(ctx, &falhas));
                }
                let mut precos: HashMap<String, i64> = HashMap::new();
                for l in &resumo.linhas {
                    if let Some(p) = l.por {
                        for m in &l.ids {
                            precos.insert(m.clone(), p);
                        }
                    }
                }
                // precos guardados na outra base nao servem para comparar
                for m in falhas.iter().filter(|_| !outra_base) {
                    if let Some(p) = estado.precos.get(m) {
                        precos.insert(m.clone(), *p);
                    }
                }
                estado.precos = precos;
                estado.menor = Some(Some(menor));
                decisao.motivo = if anterior.is_none() {
                    Motivo::Novo
                } else if preco_mudou || !novas.is_empty() {
                    Motivo::Mudou
                } else {
                    Motivo::Igual
                };
            }
            estado.base = Some(base);
        }
    }
    estado.camps = ativas;
    estado.lojas = Some(lojas_agora);
    decisao
}

/// Preco de uma loja numa checagem gravada: (loja, com estoque e ativa no site, preco na
/// unidade de comparacao).
pub type PrecoLoja<'a> = (&'a str, bool, Option<i64>);

/// Menor preco so entre as lojas que continuam monitoradas (`ativa`), sem rede: usado
/// quando uma loja e removida ou desmarcada. Loja sem estoque ou sem preco nao conta.
pub fn menor_entre_ativas(precos: &[PrecoLoja], ativa: impl Fn(&str) -> bool) -> Option<i64> {
    precos
        .iter()
        .filter(|(m, ok, _)| *ok && ativa(m))
        .filter_map(|(_, _, p)| p.filter(|v| *v > 0))
        .min()
}

/// A loja que dava o menor preço saiu do monitoramento? (nenhuma das lojas com o menor
/// preco continua ativa)
pub fn menor_saiu(precos: &[PrecoLoja], menor: i64, ativa: impl Fn(&str) -> bool) -> bool {
    let donas: Vec<&str> = precos
        .iter()
        .filter(|(_, ok, p)| *ok && *p == Some(menor))
        .map(|(m, _, _)| *m)
        .collect();
    !donas.is_empty() && !donas.iter().any(|m| ativa(m))
}

/// Estado do produto depois de tirar lojas do monitoramento: novo menor (sem gerar
/// aviso na proxima checagem por causa disso) e sem as lojas que sairam.
pub fn estado_sem_lojas(
    e: &EstadoProduto,
    novo_menor: Option<i64>,
    ativa: impl Fn(&str) -> bool,
) -> EstadoProduto {
    let mut n = e.clone();
    // sem preco nas lojas que ficaram: a proxima checagem decide (Some(None) quer dizer
    // "avisado como sumido", que nao e o caso)
    if let (Some(Some(_)), Some(v)) = (n.menor, novo_menor) {
        n.menor = Some(Some(v));
    }
    n.precos.retain(|m, _| ativa(m));
    if let Some(l) = &mut n.lojas {
        l.retain(|m| ativa(m));
    }
    n
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn tirar_loja_recalcula_o_menor() {
        let precos: Vec<PrecoLoja> = vec![
            ("a", true, Some(900)),
            ("b", true, Some(1000)),
            ("c", false, Some(500)),
            ("d", true, None),
        ];
        let sem_a = |m: &str| m != "a";
        assert_eq!(menor_entre_ativas(&precos, |_| true), Some(900));
        assert_eq!(menor_entre_ativas(&precos, sem_a), Some(1000));
        assert_eq!(
            menor_entre_ativas(&precos, |m| m == "c"),
            None,
            "sem estoque nao conta"
        );
        assert!(menor_saiu(&precos, 900, sem_a));
        assert!(!menor_saiu(&precos, 900, |_| true));
        assert!(!menor_saiu(&precos, 1000, sem_a));
        // empate: outra loja com o mesmo preco continua
        let empate: Vec<PrecoLoja> = vec![("a", true, Some(900)), ("b", true, Some(900))];
        assert!(!menor_saiu(&empate, 900, sem_a));

        let e = EstadoProduto {
            menor: Some(Some(900)),
            precos: [("a".to_string(), 900), ("b".to_string(), 1000)].into(),
            lojas: Some(vec!["a".into(), "b".into()]),
            ..EstadoProduto::default()
        };
        let n = estado_sem_lojas(&e, Some(1000), sem_a);
        assert_eq!(n.menor, Some(Some(1000)));
        assert_eq!(n.precos.len(), 1);
        assert_eq!(n.lojas, Some(vec!["b".to_string()]));
        // avisado como sumido continua assim
        let sumido = EstadoProduto {
            menor: Some(None),
            ..EstadoProduto::default()
        };
        assert_eq!(estado_sem_lojas(&sumido, Some(5), sem_a).menor, Some(None));
        // nenhuma loja que ficou tem preco: o menor antigo fica ate a proxima checagem
        assert_eq!(estado_sem_lojas(&e, None, sem_a).menor, Some(Some(900)));
    }
    use crate::hit::Hit;
    use crate::hit::testes::{camp_leve6, hit, hit_json};
    use crate::resumo::{Loja, PorLoja, resumir};
    use crate::valores::{Medida, Unidade};

    struct Cenario {
        lojas: Vec<Loja>,
        ids: Vec<String>,
        nomes: HashMap<String, String>,
        est: EstadoProduto,
    }

    impl Cenario {
        fn novo() -> Self {
            let lojas: Vec<Loja> = (0..6)
                .map(|i| Loja {
                    id: format!("m{i}"),
                    nome: format!("Loja {i}"),
                })
                .collect();
            let ids = lojas.iter().map(|l| l.id.clone()).collect();
            let nomes = lojas
                .iter()
                .map(|l| (l.id.clone(), l.nome.clone()))
                .collect();
            Cenario {
                lojas,
                ids,
                nomes,
                est: EstadoProduto::default(),
            }
        }

        fn sem_loja(&mut self, id: &str) {
            self.lojas.retain(|l| l.id != id);
            self.ids.retain(|x| x != id);
        }

        fn checar(&mut self, pl: Vec<(&str, PorLoja)>, alvo: Option<i64>) -> Decisao {
            let mapa: HashMap<String, PorLoja> =
                pl.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
            let r = resumir(
                &self.lojas,
                Some(Medida {
                    valor: 2.0,
                    unidade: Unidade::L,
                }),
                &mapa,
                &[],
            );
            let ctx = Contexto {
                ids_lojas: &self.ids,
                nomes: &self.nomes,
            };
            processar(&mut self.est, &r, alvo, &ctx)
        }
    }

    fn p(m: &str, por: f64) -> PorLoja {
        PorLoja::Hit(hit(m, por, 5.0))
    }
    fn sem_est(m: &str) -> PorLoja {
        PorLoja::Hit(hit(m, 9.0, 0.0))
    }
    fn com_camp(m: &str, est: f64) -> PorLoja {
        PorLoja::Hit(
            Hit::de_json(&hit_json(m, "111", 10.0, 9.0, est, 2.0, "L", camp_leve6())).unwrap(),
        )
    }

    #[test]
    fn primeira_vez_igual_e_mudou() {
        let mut c = Cenario::novo();
        let d = c.checar(vec![("m0", p("m0", 9.0))], None);
        assert_eq!(d.motivo, Motivo::Novo);
        assert_eq!(
            d.avisos,
            vec![TipoAviso::Preco {
                anterior: None,
                novo: 900
            }]
        );
        let d = c.checar(vec![("m0", p("m0", 9.0))], None);
        assert_eq!((d.motivo, d.avisos.len()), (Motivo::Igual, 0));
        let d = c.checar(vec![("m0", p("m0", 8.5))], None);
        assert_eq!(d.motivo, Motivo::Mudou);
        assert_eq!(
            d.avisos,
            vec![TipoAviso::Preco {
                anterior: Some(900),
                novo: 850
            }]
        );
        // alta e o mesmo tipo de aviso
        let d = c.checar(vec![("m0", p("m0", 9.5))], None);
        assert_eq!(
            d.avisos,
            vec![TipoAviso::Preco {
                anterior: Some(850),
                novo: 950
            }]
        );
    }

    #[test]
    fn campanha_nova_avisa_sem_mudar_preco_e_nao_repete() {
        let mut c = Cenario::novo();
        c.checar(vec![("m0", p("m0", 9.0))], None);
        let d = c.checar(vec![("m0", com_camp("m0", 5.0))], None);
        assert_eq!(d.motivo, Motivo::Mudou);
        assert_eq!(
            d.avisos,
            vec![TipoAviso::CampanhaNova {
                titulos: vec!["Leve 6 & Pague 4".into()]
            }]
        );
        let d = c.checar(vec![("m0", com_camp("m0", 5.0))], None);
        assert!(d.avisos.is_empty());
    }

    #[test]
    fn alvo_so_estritamente_abaixo() {
        let mut c = Cenario::novo();
        assert!(
            !c.checar(vec![("m0", p("m0", 9.0))], Some(900))
                .abaixo_do_alvo
        );
        assert!(
            c.checar(vec![("m0", p("m0", 8.99))], Some(900))
                .abaixo_do_alvo
        );
    }

    #[test]
    fn sumido_avisa_uma_vez_apos_tres_e_a_volta_avisa() {
        let mut c = Cenario::novo();
        c.checar(vec![("m0", p("m0", 9.0))], None);
        let mut avisos = 0;
        for _ in 0..CHECAGENS_PARA_SUMIDO + 2 {
            avisos += c.checar(vec![("m0", sem_est("m0"))], None).avisos.len();
        }
        assert_eq!(avisos, 1);
        let d = c.checar(vec![("m0", p("m0", 9.0))], None);
        assert_eq!(
            d.avisos,
            vec![TipoAviso::Preco {
                anterior: None,
                novo: 900
            }]
        );
    }

    #[test]
    fn sem_dados_nao_mexe_no_estado() {
        let mut c = Cenario::novo();
        let pl = (0..6)
            .map(|i| {
                (
                    ["m0", "m1", "m2", "m3", "m4", "m5"][i],
                    PorLoja::SemResposta,
                )
            })
            .collect();
        let d = c.checar(pl, None);
        assert_eq!(d.motivo, Motivo::SemDados);
        assert_eq!(c.est, EstadoProduto::default());
    }

    #[test]
    fn alta_com_a_mais_barata_sem_resposta_espera_e_queda_avisa() {
        let mut c = Cenario::novo();
        c.checar(vec![("m0", p("m0", 10.0)), ("m1", p("m1", 9.0))], None);
        let d = c.checar(
            vec![("m0", p("m0", 10.0)), ("m1", PorLoja::SemResposta)],
            None,
        );
        assert_eq!(d.motivo, Motivo::Parcial);
        assert_eq!(c.est.menor, Some(Some(900)));
        let d = c.checar(
            vec![("m0", p("m0", 8.0)), ("m1", PorLoja::SemResposta)],
            None,
        );
        assert_eq!(d.motivo, Motivo::Mudou);
        assert_eq!(c.est.precos.get("m1"), Some(&900));
    }

    #[test]
    fn falha_parcial_nao_conta_sumido_e_campanha_nao_volta_como_nova() {
        let mut c = Cenario::novo();
        c.checar(
            vec![("m0", p("m0", 9.0)), ("m1", com_camp("m1", 5.0))],
            None,
        );
        for _ in 0..CHECAGENS_PARA_SUMIDO + 1 {
            let d = c.checar(
                vec![("m0", sem_est("m0")), ("m1", PorLoja::SemResposta)],
                None,
            );
            assert_eq!((d.motivo, d.avisos.len()), (Motivo::Parcial, 0));
        }
        assert_eq!(c.est.sumido, 0);
        c.checar(
            vec![("m0", p("m0", 9.0)), ("m1", PorLoja::SemResposta)],
            None,
        );
        let d = c.checar(
            vec![("m0", p("m0", 9.0)), ("m1", com_camp("m1", 5.0))],
            None,
        );
        assert!(d.avisos.is_empty());
    }

    #[test]
    fn campanha_so_com_estoque_e_nao_volta_como_nova() {
        let mut c = Cenario::novo();
        c.checar(vec![("m0", p("m0", 9.0))], None);
        let d = c.checar(
            vec![("m0", p("m0", 9.0)), ("m1", com_camp("m1", 0.0))],
            None,
        );
        assert!(d.avisos.is_empty());
        let d = c.checar(
            vec![("m0", p("m0", 9.0)), ("m1", com_camp("m1", 5.0))],
            None,
        );
        assert_eq!(d.avisos.len(), 1);
        let d = c.checar(
            vec![("m0", p("m0", 9.0)), ("m1", com_camp("m1", 0.0))],
            None,
        );
        assert!(d.avisos.is_empty() && c.est.camps.contains(&"c1".to_string()));
        let d = c.checar(
            vec![("m0", p("m0", 9.0)), ("m1", com_camp("m1", 5.0))],
            None,
        );
        assert!(d.avisos.is_empty());
    }

    #[test]
    fn estreia_espera_tres_e_sai_com_nota() {
        let mut c = Cenario::novo();
        let parte = || {
            vec![
                ("m0", p("m0", 9.0)),
                ("m1", PorLoja::SemResposta),
                ("m2", PorLoja::SemResposta),
            ]
        };
        for k in 0..ESTREIA_ESPERA {
            let d = c.checar(parte(), None);
            assert_eq!(d.motivo, Motivo::Estreia);
            assert_eq!(c.est.espera, k + 1);
        }
        let d = c.checar(parte(), None);
        assert_eq!(d.motivo, Motivo::Novo);
        assert_eq!(
            d.nota.as_deref(),
            Some("2 lojas sem resposta: Loja 1, Loja 2. O menor preço pode ser outro.")
        );
        assert_eq!(c.est.espera, 0);
        let d = c.checar(parte(), None);
        assert_eq!(d.motivo, Motivo::Igual);
        // todas responderam antes do fim da espera: sai sem nota
        let mut c = Cenario::novo();
        c.checar(parte(), None);
        let cheio = vec![
            ("m0", p("m0", 9.0)),
            ("m1", p("m1", 9.0)),
            ("m2", p("m2", 9.0)),
        ];
        let d = c.checar(cheio, None);
        assert_eq!((d.motivo, d.nota), (Motivo::Novo, None));
        // sem preco nas que responderam: continua esperando
        let mut c = Cenario::novo();
        for _ in 0..ESTREIA_ESPERA + 2 {
            let d = c.checar(
                vec![("m0", PorLoja::SemProduto), ("m1", PorLoja::SemResposta)],
                None,
            );
            assert!(matches!(d.motivo, Motivo::Estreia | Motivo::Parcial));
        }
    }

    #[test]
    fn lojas_mudaram_avisa_com_nota_uma_vez() {
        let mut c = Cenario::novo();
        c.checar(vec![("m0", p("m0", 9.0)), ("m1", p("m1", 8.0))], None);
        c.sem_loja("m1");
        let todas = |por: f64| -> Vec<(&'static str, PorLoja)> {
            ["m0", "m2", "m3", "m4", "m5"]
                .into_iter()
                .map(|m| (m, p(m, por)))
                .collect()
        };
        let d = c.checar(todas(9.0), None);
        assert_eq!(d.motivo, Motivo::Mudou);
        let nota = d.nota.unwrap();
        assert!(
            nota.starts_with("Lojas monitoradas alteradas desde a checagem anterior: − Loja 1."),
            "{nota}"
        );
        let d = c.checar(todas(8.5), None);
        assert_eq!(d.avisos.len(), 1);
        assert!(d.nota.is_none());
    }

    #[test]
    fn loja_com_outra_medida_que_sai_nao_gera_aviso() {
        let com = |m: &str, por: f64, med: f64| {
            PorLoja::Hit(
                Hit::de_json(&hit_json(
                    m,
                    "111",
                    10.0,
                    por,
                    5.0,
                    med,
                    "L",
                    serde_json::json!({}),
                ))
                .unwrap(),
            )
        };
        let mut c = Cenario::novo();
        // 2 L a 9,00 e 1 L a 9,00: compara por litro
        let duas = || vec![("m0", com("m0", 9.0, 2.0)), ("m1", com("m1", 9.0, 1.0))];
        assert_eq!(c.checar(duas(), None).motivo, Motivo::Novo);
        assert_eq!(c.est.menor, Some(Some(450)));
        assert_eq!(c.est.base, Some(Base::Por(Unidade::L)));
        // a de 1 L saiu: volta para a embalagem, sem aviso
        let uma = |v: f64| vec![("m0", com("m0", v, 2.0))];
        let d = c.checar(uma(9.0), None);
        assert_eq!((d.motivo, d.avisos.len()), (Motivo::Igual, 0));
        assert_eq!(c.est.menor, Some(Some(900)));
        assert_eq!(c.est.base, Some(Base::Embalagem));
        // mudanca de verdade na mesma base avisa
        let d = c.checar(uma(8.0), None);
        assert_eq!(
            d.avisos,
            vec![TipoAviso::Preco {
                anterior: Some(900),
                novo: 800
            }]
        );
        // estado de antes da 0.5.3 (base desconhecida) compara como sempre
        c.est.base = None;
        assert_eq!(c.checar(uma(7.0), None).avisos.len(), 1);
    }
}
