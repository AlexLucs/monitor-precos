//! Importacao unica dos arquivos do mateusmais_to_rss_v8.py: configuracao e estado (ja lidos
//! pelo app) e o historico bruto (_historico.json e _historico_arquivo.json).
//!
//! O historico do Python so guarda a(s) loja(s) mais barata(s) de cada checagem: as outras
//! ficam sem linha de preco (desconhecidas), nunca como "sem o produto".

use std::collections::{BTreeMap, HashMap};

use nucleo::decisao::EstadoProduto;
use nucleo::valores::{Medida, Unidade, centavos};
use serde_json::Value;

use crate::banco::{
    Banco, CampanhaGravar, LojaDb, NovaChecagem, Origem, PrecoGravar, ProdutoDb, Res,
    ResultadoGravar, Situacao, erro, gravar_checagem_em, gravar_meta_em, meta_em, salvar_estado_em,
    salvar_lojas_em, salvar_produtos_em,
};

/// Marcas do historico do Python (bits), mantidas no banco.
pub const MARCA_ITEM: i64 = 1;
pub const MARCA_CAMP: i64 = 2;
pub const MARCA_HORA: i64 = 4;

#[derive(Debug, Clone, Default)]
pub struct Importacao {
    pub lojas: Vec<LojaDb>,
    /// market_id -> nomes anteriores (do mais antigo ao mais novo).
    pub nomes_anteriores: HashMap<String, Vec<String>>,
    pub produtos: Vec<ProdutoDb>,
    pub estados: HashMap<String, EstadoProduto>,
    /// market_id -> external_code.
    pub ext: HashMap<String, String>,
    /// _historico.json e, se existir, _historico_arquivo.json.
    pub historicos: Vec<Value>,
    /// Quando a importacao foi feita (texto que fica no banco).
    pub agora: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RelatorioImportacao {
    pub lojas: usize,
    pub produtos: usize,
    /// Produtos so do historico (removidos da configuracao): entram pausados.
    pub produtos_so_historico: usize,
    pub checagens: usize,
    pub resultados: usize,
    pub estados: usize,
    /// Pontos repetidos entre historico e arquivo (mesmo produto e horario).
    pub repetidos: usize,
}

/// Um ponto do historico de um produto, como o pontos_produto do Python.
#[derive(Debug, Clone, PartialEq)]
struct Ponto {
    instante: String,
    menor: Option<i64>,
    de: Option<i64>,
    pu: Option<i64>,
    lojas: Vec<String>,
    marcas: i64,
    campanhas: Vec<CampanhaGravar>,
}

fn reais_para_centavos(v: Option<&Value>) -> Option<i64> {
    v.and_then(Value::as_f64)
        .filter(|f| f.is_finite())
        .map(centavos)
}

/// Tabelas do topo do historico: lojas [{id, nome}] e campanhas [{id, titulo, loja}].
struct Tabelas {
    lojas: Vec<(String, String)>,
    campanhas: Vec<(String, String, String)>,
}

fn tabelas(h: &Value) -> Tabelas {
    let txt = |v: &Value, k: &str| match v.get(k) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    };
    Tabelas {
        lojas: h
            .get("lojas")
            .and_then(Value::as_array)
            .map(|l| l.iter().map(|e| (txt(e, "id"), txt(e, "nome"))).collect())
            .unwrap_or_default(),
        campanhas: h
            .get("campanhas")
            .and_then(Value::as_array)
            .map(|l| {
                l.iter()
                    .map(|e| (txt(e, "id"), txt(e, "titulo"), txt(e, "loja")))
                    .collect()
            })
            .unwrap_or_default(),
    }
}

fn indices(v: Option<&Value>) -> Vec<usize> {
    v.and_then(Value::as_array)
        .map(|l| {
            l.iter()
                .filter_map(Value::as_u64)
                .map(|i| i as usize)
                .collect()
        })
        .unwrap_or_default()
}

/// Pontos de um produto (um registro "produtos[bc]" do historico).
fn pontos(reg: &Value, t: &Tabelas, nome_para_id: &HashMap<String, String>) -> Vec<Ponto> {
    let id_loja = |i: usize| t.lojas.get(i).map(|(id, _)| id.clone());
    let por_nome = |n: &Value| {
        n.as_str()
            .and_then(|n| nome_para_id.get(n).cloned().or_else(|| Some(n.to_string())))
    };
    let mut saida = Vec::new();
    let Some(dias) = reg.get("dias").and_then(Value::as_object) else {
        return saida;
    };
    let dias: BTreeMap<&String, &Value> = dias.iter().collect();
    for (dia, r) in dias {
        let chs = r
            .get("checagens")
            .and_then(Value::as_array)
            .filter(|c| !c.is_empty());
        if let Some(chs) = chs {
            for c in chs {
                let Some(c) = c.as_array() else { continue };
                let Some(hora) = c.first().and_then(Value::as_str).filter(|h| hora_valida(h))
                else {
                    continue;
                };
                let campanhas = indices(c.get(6))
                    .into_iter()
                    .filter_map(|i| t.campanhas.get(i))
                    .map(|(id, titulo, loja)| CampanhaGravar {
                        id: id.clone(),
                        market_id: nome_para_id.get(loja).cloned().unwrap_or(loja.clone()),
                        titulo: titulo.clone(),
                        inicio: None,
                        fim: None,
                    })
                    .collect();
                saida.push(Ponto {
                    instante: format!("{dia}T{hora}"),
                    menor: reais_para_centavos(c.get(1)),
                    de: reais_para_centavos(c.get(2)),
                    pu: reais_para_centavos(c.get(3)),
                    lojas: indices(c.get(4)).into_iter().filter_map(id_loja).collect(),
                    marcas: c.get(5).and_then(Value::as_i64).unwrap_or(0),
                    campanhas,
                });
            }
            continue;
        }
        // dia gravado pela v1/v2: menor do dia (hora nao registrada) + ultima checagem
        let Some(menor) = reais_para_centavos(r.get("menor")) else {
            continue;
        };
        let camp = r
            .get("camp")
            .and_then(Value::as_str)
            .is_some_and(|c| !c.is_empty());
        let mc = if camp { MARCA_CAMP } else { 0 };
        let lojas = |k: &str| -> Vec<String> {
            r.get(k)
                .and_then(Value::as_array)
                .map(|l| l.iter().filter_map(por_nome).collect())
                .unwrap_or_default()
        };
        let pu = reais_para_centavos(r.get("pu"));
        let de = reais_para_centavos(r.get("de"));
        let ultimo = reais_para_centavos(r.get("ultimo"));
        let ultimo_em = r
            .get("ultimo_em")
            .and_then(Value::as_str)
            .filter(|h| hora_valida(h));
        match (ultimo, ultimo_em) {
            (Some(u), Some(ue)) => {
                let igual = u == menor;
                if !igual {
                    saida.push(Ponto {
                        instante: format!("{dia}T00:00"),
                        menor: Some(menor),
                        de,
                        pu,
                        lojas: lojas("lojas"),
                        marcas: mc | MARCA_HORA,
                        campanhas: vec![],
                    });
                }
                let pu_u = match (
                    r.get("pu").and_then(Value::as_f64),
                    r.get("menor").and_then(Value::as_f64),
                ) {
                    (Some(p), Some(m)) if p > 0.0 && m > 0.0 => {
                        Some(centavos(u as f64 / 100.0 / (m / p)))
                    }
                    _ => None,
                };
                saida.push(Ponto {
                    instante: format!("{dia}T{ue}"),
                    menor: Some(u),
                    de: if igual { de } else { None },
                    pu: pu_u,
                    lojas: lojas("ultimo_lojas"),
                    marcas: mc,
                    campanhas: vec![],
                });
            }
            _ => saida.push(Ponto {
                instante: format!("{dia}T12:00"),
                menor: Some(menor),
                de,
                pu,
                lojas: lojas("lojas"),
                marcas: mc | MARCA_HORA,
                campanhas: vec![],
            }),
        }
    }
    saida
}

/// "HH:MM"
fn hora_valida(h: &str) -> bool {
    let b = h.as_bytes();
    b.len() == 5 && b[2] == b':' && [0, 1, 3, 4].iter().all(|&i| b[i].is_ascii_digit())
}

fn medida_do_historico(reg: &Value) -> Option<Medida> {
    let valor = reg.get("medida").and_then(Value::as_f64)?;
    let unidade = match reg.get("unidade").and_then(Value::as_str)? {
        "L" | "l" => Unidade::L,
        "kg" | "Kg" | "KG" => Unidade::Kg,
        "un" | "Un" | "UN" => Unidade::Un,
        _ => return None,
    };
    Some(Medida { valor, unidade })
}

pub fn importar(banco: &mut Banco, imp: &Importacao) -> Res<RelatorioImportacao> {
    let t = banco.escrita()?;
    if let Some(quando) = meta_em(&t, "importado_em")? {
        return Err(format!(
            "os dados do Python já foram importados em {quando}; nada foi gravado"
        ));
    }
    let mut rel = RelatorioImportacao::default();

    // nomes (atuais e antigos) -> market_id, para os registros que guardam nomes
    let mut nome_para_id: HashMap<String, String> = HashMap::new();
    for (m, nomes) in &imp.nomes_anteriores {
        for n in nomes {
            nome_para_id.insert(n.clone(), m.clone());
        }
    }
    for h in &imp.historicos {
        for (id, nome) in tabelas(h).lojas {
            if !id.is_empty() {
                nome_para_id.insert(nome, id);
            }
        }
    }
    for l in &imp.lojas {
        nome_para_id.insert(l.nome.clone(), l.market_id.clone());
    }

    let mut lojas = imp.lojas.clone();
    for l in &mut lojas {
        if let Some(e) = imp.ext.get(&l.market_id) {
            l.ext = Some(e.clone());
        }
    }
    // nomes anteriores entram primeiro, para a tabela nomes_loja guardar a sequencia
    for l in &imp.lojas {
        for antigo in imp.nomes_anteriores.get(&l.market_id).into_iter().flatten() {
            t.execute(
                "INSERT OR IGNORE INTO nomes_loja (market_id, nome) VALUES (?1, ?2)",
                rusqlite::params![l.market_id, antigo],
            )
            .map_err(erro)?;
        }
    }
    salvar_lojas_em(&t, &lojas)?;
    rel.lojas = lojas.len();

    // produtos da configuracao + os que so existem no historico (pausados)
    let mut produtos = imp.produtos.clone();
    let mut pontos_por: BTreeMap<String, BTreeMap<String, Ponto>> = BTreeMap::new();
    for h in &imp.historicos {
        let tab = tabelas(h);
        let Some(regs) = h.get("produtos").and_then(Value::as_object) else {
            continue;
        };
        for (bc, reg) in regs {
            if !produtos.iter().any(|p| &p.barcode == bc) {
                produtos.push(ProdutoDb {
                    barcode: bc.clone(),
                    nome: reg
                        .get("nome")
                        .and_then(Value::as_str)
                        .unwrap_or(bc)
                        .to_string(),
                    medida: medida_do_historico(reg),
                    alvo: reais_para_centavos(reg.get("alvo")),
                    ativo: false,
                });
                rel.produtos_so_historico += 1;
            }
            let destino = pontos_por.entry(bc.clone()).or_default();
            for p in pontos(reg, &tab, &nome_para_id) {
                if destino.contains_key(&p.instante) {
                    rel.repetidos += 1;
                } else {
                    destino.insert(p.instante.clone(), p);
                }
            }
        }
    }
    salvar_produtos_em(&t, &produtos)?;
    rel.produtos = produtos.len();

    // uma checagem por horario, com os produtos daquele horario
    let mut por_instante: BTreeMap<String, Vec<ResultadoGravar>> = BTreeMap::new();
    for (bc, pts) in pontos_por {
        for (instante, p) in pts {
            let precos = match p.menor {
                Some(m) => p
                    .lojas
                    .iter()
                    .map(|id| PrecoGravar {
                        market_id: id.clone(),
                        situacao: Some(Situacao::Ok),
                        por_cmp: Some(m),
                        ..PrecoGravar::default()
                    })
                    .collect(),
                None => vec![],
            };
            por_instante
                .entry(instante)
                .or_default()
                .push(ResultadoGravar {
                    barcode: bc.clone(),
                    menor: p.menor,
                    de: p.de,
                    por_unidade: p.pu,
                    motivo: if p.menor.is_some() {
                        "importado"
                    } else {
                        "importado_sumido"
                    }
                    .into(),
                    marcas: p.marcas,
                    precos,
                    campanhas: p.campanhas,
                    ..ResultadoGravar::default()
                });
        }
    }
    for (instante, mut resultados) in por_instante {
        for r in &mut resultados {
            r.precos.dedup_by(|a, b| a.market_id == b.market_id);
            r.campanhas
                .dedup_by(|a, b| a.id == b.id && a.market_id == b.market_id);
        }
        rel.resultados += resultados.len();
        gravar_checagem_em(
            &t,
            &NovaChecagem {
                inicio: instante.clone(),
                fim: instante,
                origem: Origem::Importada,
                modo: "importado".into(),
                pedidos: 0,
                repetidos: 0,
                erros: 0,
                resultados,
            },
        )?;
        rel.checagens += 1;
    }

    for (bc, e) in &imp.estados {
        salvar_estado_em(&t, bc, e)?;
        rel.estados += 1;
    }
    gravar_meta_em(&t, "importado_em", &imp.agora)?;
    t.commit().map_err(erro)?;
    Ok(rel)
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn loja(id: &str, nome: &str) -> LojaDb {
        LojaDb {
            market_id: id.into(),
            nome: nome.into(),
            ativa: true,
            ext: None,
        }
    }

    fn base() -> Importacao {
        Importacao {
            lojas: vec![loja("a", "Loja A"), loja("b", "Loja B nova")],
            nomes_anteriores: HashMap::from([("b".to_string(), vec!["Loja B".to_string()])]),
            produtos: vec![ProdutoDb {
                barcode: "0001".into(),
                nome: "Coca".into(),
                medida: Some(Medida {
                    valor: 2.0,
                    unidade: Unidade::L,
                }),
                alvo: None,
                ativo: true,
            }],
            estados: HashMap::from([(
                "0001".to_string(),
                EstadoProduto {
                    menor: Some(Some(1099)),
                    ..EstadoProduto::default()
                },
            )]),
            ext: HashMap::from([("a".to_string(), "34".to_string())]),
            historicos: vec![json!({
                "lojas": [{"id": "a", "nome": "Loja A"}, {"id": "b", "nome": "Loja B"}],
                "campanhas": [{"id": "c1", "titulo": "Leve 6", "loja": "Loja A"}],
                "produtos": {
                    "0001": {"nome": "Coca", "dias": {
                        // v3: checagens compactas
                        "2026-11-05": {"menor": 10.99, "checagens": [
                            ["08:00", 10.99, 11.79, 5.5, [0, 1], 3, [0]],
                            ["14:00", null, null, null, [], 0, []]
                        ]},
                        // v1: so o menor do dia
                        "2026-11-04": {"menor": 11.49, "lojas": ["Loja B"], "de": 11.79, "pu": 5.745}
                    }},
                    // removido da configuracao
                    "0002": {"nome": "Velho", "unidade": "kg", "medida": 1.0, "dias": {
                        "2026-11-05": {"menor": 9.0, "lojas": ["Loja A"], "pu": 9.0,
                                       "ultimo": 9.5, "ultimo_em": "08:00", "ultimo_lojas": ["Loja A"]}
                    }}
                }
            })],
            agora: "2026-12-16T09:00:00-03:00".into(),
        }
    }

    #[test]
    fn importa_config_estado_e_historico() {
        let mut b = Banco::em_memoria().expect("banco");
        let r = importar(&mut b, &base()).expect("importa");
        assert_eq!(r.lojas, 2);
        assert_eq!((r.produtos, r.produtos_so_historico), (2, 1));
        // 0001: 11-04T12:00, 11-05T08:00, 11-05T14:00; 0002: 11-05T00:00 e 11-05T08:00
        assert_eq!(r.resultados, 5);
        assert_eq!(r.checagens, 4, "08:00 de 11-05 e uma checagem so");
        assert_eq!(b.nomes_anteriores("b").expect("nomes"), ["Loja B"]);
        let lojas = b.lojas().expect("lojas");
        assert_eq!(lojas[0].ext.as_deref(), Some("34"));
        let p = b.produtos().expect("produtos");
        assert!(!p[1].ativo && p[1].nome == "Velho");
        assert_eq!(
            b.estados().expect("estados")["0001"].menor,
            Some(Some(1099))
        );
        let res = b.resumo().expect("resumo");
        assert_eq!((res[0].dias, res[0].checagens), (2, 3));
        assert_eq!((res[0].menor, res[0].maior), (Some(1099), Some(1149)));
        assert_eq!((res[1].menor, res[1].maior), (Some(900), Some(950)));
    }

    #[test]
    fn so_as_lojas_mais_baratas_ficam_ok_e_as_outras_sem_linha() {
        let mut b = Banco::em_memoria().expect("banco");
        importar(&mut b, &base()).expect("importa");
        // checagem 1 = 2026-11-04T12:00 (v1, loja pelo nome antigo "Loja B")
        let p = b.precos_da_checagem(1, "0001").expect("precos");
        assert_eq!(p.len(), 1);
        assert_eq!(
            (p[0].market_id.as_str(), p[0].situacao),
            ("b", Some(Situacao::Ok))
        );
        assert_eq!(p[0].por_cmp, Some(1149));
        // sem estoque em todas: resultado sem menor e sem linhas de preco
        assert_eq!(b.contar("precos").expect("precos"), 1 + 2 + 1 + 1);
        assert_eq!(b.contar("campanhas_checagem").expect("camps"), 1);
    }

    #[test]
    fn segunda_importacao_e_recusada_sem_gravar() {
        let mut b = Banco::em_memoria().expect("banco");
        importar(&mut b, &base()).expect("importa");
        let antes = b.contar("checagens").expect("conta");
        let e = importar(&mut b, &base()).expect_err("recusa");
        assert!(e.contains("já foram importados em 2026-12-16"), "{e}");
        assert_eq!(b.contar("checagens").expect("conta"), antes);
    }

    #[test]
    fn historico_e_arquivo_com_o_mesmo_ponto_nao_duplica() {
        let mut b = Banco::em_memoria().expect("banco");
        let mut imp = base();
        imp.historicos.push(imp.historicos[0].clone());
        let r = importar(&mut b, &imp).expect("importa");
        assert_eq!(r.resultados, 5);
        assert_eq!(r.repetidos, 5);
    }

    #[test]
    fn historico_ilegivel_por_partes_nao_quebra() {
        let mut b = Banco::em_memoria().expect("banco");
        let mut imp = base();
        imp.historicos = vec![json!({"produtos": {"0001": {"dias": {
            "2026-11-01": {"checagens": [["x"], 5, ["09:00", "abc", null, null, [99], 0, [7]]]},
            "2026-11-02": "lixo"
        }}}})];
        let r = importar(&mut b, &imp).expect("importa");
        assert_eq!(r.resultados, 1);
        assert_eq!(b.contar("precos").expect("precos"), 0);
    }
}
