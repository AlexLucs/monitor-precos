//! O comando --checar: consulta (ou le um arquivo de respostas), aplica as regras e
//! mostra o resultado por produto. Com --config, so le os arquivos do Python; sem ele,
//! le e grava no banco.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use mateus::constantes::{API_BASE, PRAZO_REDE};
use mateus::consulta::{Etapas, Pedido, ResultadoLoja, por_codigo};
use mateus::fila::{Ritmo, Sorteio};
use mateus::http::Cliente;
use mateus::lojas::lojas_ext;
use nucleo::decisao::{Contexto, Decisao, EstadoProduto, Motivo, TipoAviso, processar};
use nucleo::hit::{Hit, melhor_hit};
use nucleo::resumo::{Loja, PorLoja, Resumo, grupos_equivalentes, resumir};
use nucleo::valores::{Unidade, centavos, reais};
use serde_json::{Value, json};

use crate::config::{Config, Estado, ProdutoCfg, ler_config, ler_estado, resolver_local};
use mateus::lojas::Local;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Opcoes {
    /// Modo so leitura com os arquivos do Python; None = banco.
    pub config: Option<PathBuf>,
    /// Banco (None = o da pasta dos dados, ver `banco::caminho_padrao`).
    pub banco: Option<PathBuf>,
    pub estado: Option<PathBuf>,
    pub local: Option<PathBuf>,
    pub arquivo: Option<PathBuf>,
    pub json: bool,
    /// So estes codigos de barras (agenda); None = todos os ativos.
    pub so: Option<Vec<String>>,
    /// Checagem feita pela agenda (grava origem "agenda").
    pub agenda: bool,
}

#[derive(Debug, Clone)]
pub struct ResultadoProduto {
    pub nome: String,
    pub barcode: String,
    pub resumo: Resumo,
    pub decisao: Decisao,
    /// Ultimo menor preco avisado antes desta checagem.
    pub anterior: Option<i64>,
    /// Estava avisado como sem preco em todas as lojas.
    pub sumido_antes: bool,
    /// Estado depois desta checagem.
    pub estado: EstadoProduto,
}

#[derive(Debug, Clone)]
pub struct Relatorio {
    pub avisos: Vec<String>,
    pub sem_codigo: Vec<String>,
    pub lojas: Vec<Loja>,
    pub grupos: Vec<Vec<String>>,
    pub produtos: Vec<ResultadoProduto>,
    pub etapas: Etapas,
    pub tempo: Duration,
    pub origem: String,
    /// external_code das lojas usado nesta checagem.
    pub ext: HashMap<String, String>,
    /// Id da checagem gravada no banco (None = nada gravado).
    pub gravado: Option<i64>,
}

pub fn texto_motivo(m: Motivo) -> &'static str {
    match m {
        Motivo::Novo => "aviso novo (primeira vez)",
        Motivo::Mudou => "aviso novo (menor preço mudou ou campanha nova)",
        Motivo::Igual => "nenhum aviso (menor preço igual)",
        Motivo::Sumido => "nenhum aviso (sem estoque em todas as lojas)",
        Motivo::AvisoSumido => "aviso de produto sumido",
        Motivo::SemDados => "nenhum aviso (sem resposta)",
        Motivo::Estreia => {
            "nenhum aviso (produto novo com loja sem resposta; espera até 3 checagens)"
        }
        Motivo::Parcial => {
            "nenhum aviso (loja sem resposta; aumento ou sumiço espera checagem completa)"
        }
    }
}

pub fn chave_motivo(m: Motivo) -> &'static str {
    match m {
        Motivo::Novo => "novo",
        Motivo::Mudou => "mudou",
        Motivo::Igual => "igual",
        Motivo::Sumido => "sumido",
        Motivo::AvisoSumido => "aviso_sumido",
        Motivo::SemDados => "sem_dados",
        Motivo::Estreia => "estreia",
        Motivo::Parcial => "parcial",
    }
}

/// Resultados alinhados aos pedidos, lidos de um arquivo de respostas gravado.
fn do_arquivo(caminho: &std::path::Path, pedidos: &[Pedido]) -> Result<Vec<ResultadoLoja>, String> {
    let v = mateus::resposta::limpar_json(crate::config::ler_json(caminho)?);
    let hits: Vec<Hit> = mateus::resposta::todos_hits(&v)
        .iter()
        .filter_map(Hit::de_json)
        .collect();
    Ok(pedidos
        .iter()
        .map(|p| {
            ResultadoLoja::Hits(
                hits.iter()
                    .filter(|h| {
                        h.market_id.as_deref() == Some(p.market_id.as_str())
                            && h.barcode == p.barcode
                    })
                    .cloned()
                    .collect(),
            )
        })
        .collect())
}

/// Entrada da checagem, venha dos arquivos do Python ou do banco.
pub(crate) struct Entrada {
    pub(crate) cfg: Config,
    pub(crate) estado: Estado,
    pub(crate) local: Option<Local>,
    /// Pedir de novo os codigos das lojas (external_code) a API.
    pub(crate) renovar_ext: bool,
    pub(crate) avisos: Vec<String>,
}

pub fn checar(op: &Opcoes) -> Result<Relatorio, String> {
    let inicio = Instant::now();
    match &op.config {
        Some(c) => {
            let cfg = ler_config(c)?;
            let mut avisos = Vec::new();
            let estado = match &op.estado {
                Some(c) => {
                    let (e, aviso) = ler_estado(c);
                    avisos.extend(aviso);
                    e
                }
                None => {
                    avisos.push(
                        "sem --estado: todos os produtos contam como primeira checagem".to_string(),
                    );
                    Estado::default()
                }
            };
            let local = op.local.as_deref().map(resolver_local).transpose()?;
            calcular(
                Entrada {
                    cfg,
                    estado,
                    renovar_ext: local.is_some(),
                    local,
                    avisos,
                },
                op,
                inicio,
            )
        }
        None => crate::banco::checar_no_banco(op, inicio),
    }
}

pub(crate) fn calcular(
    entrada: Entrada,
    op: &Opcoes,
    inicio: Instant,
) -> Result<Relatorio, String> {
    let Entrada {
        cfg,
        estado,
        local,
        renovar_ext,
        mut avisos,
    } = entrada;
    let lojas: Vec<Loja> = cfg
        .lojas
        .iter()
        .filter(|l| l.ativo)
        .map(|l| Loja {
            id: l.market_id.clone(),
            nome: l.nome.clone(),
        })
        .collect();
    let ids: Vec<String> = lojas.iter().map(|l| l.id.clone()).collect();
    let nomes: HashMap<String, String> = cfg
        .lojas
        .iter()
        .map(|l| (l.market_id.clone(), l.nome.clone()))
        .collect();
    let ativos: Vec<&ProdutoCfg> = cfg
        .produtos
        .iter()
        .filter(|p| p.ativo && p.barcode.is_some())
        .collect();
    let sem_codigo = cfg
        .produtos
        .iter()
        .filter(|p| p.ativo && p.barcode.is_none())
        .map(|p| p.nome.clone())
        .collect();
    let pedidos: Vec<Pedido> = ativos
        .iter()
        .flat_map(|p| {
            ids.iter().map(|m| Pedido {
                market_id: m.clone(),
                barcode: p.barcode.clone().unwrap_or_default(),
            })
        })
        .collect();

    let mut ext = estado.lojas_ext.clone();
    let (resultados, etapas, origem) = match &op.arquivo {
        Some(a) => (
            do_arquivo(a, &pedidos)?,
            Etapas {
                modos: vec!["arquivo"],
                ..Etapas::default()
            },
            format!("arquivo {}", a.display()),
        ),
        None => {
            let cliente = Cliente::novo(API_BASE);
            let prazo = Instant::now() + PRAZO_REDE;
            match &local {
                // codigos pedidos ha menos de um dia: valem os guardados
                Some(_) if !renovar_ext => {}
                Some(local) => match lojas_ext(&cliente, local, &ids, prazo) {
                    Some(e) => ext = e,
                    None => avisos.push(
                        "lojas da API sem resposta: usando o código das lojas do estado".into(),
                    ),
                },
                None => avisos.push(
                    "sem localização: lojas equivalentes pelo código guardado no estado".into(),
                ),
            }
            let (r, et) = por_codigo(
                &cliente,
                &ids,
                &pedidos,
                &Ritmo::default(),
                &mut Sorteio::do_relogio(),
                prazo,
            );
            (r, et, API_BASE.to_string())
        }
    };

    let mut dados: Vec<HashMap<String, PorLoja>> = Vec::new();
    for (k, p) in ativos.iter().enumerate() {
        let bc = p.barcode.as_deref().unwrap_or_default();
        let mut por_loja = HashMap::new();
        for (j, m) in ids.iter().enumerate() {
            let v = match resultados.get(k * ids.len() + j) {
                Some(ResultadoLoja::Hits(h)) => match melhor_hit(h, bc) {
                    Some(h) => PorLoja::Hit(h),
                    None => PorLoja::SemProduto,
                },
                _ => PorLoja::SemResposta,
            };
            por_loja.insert(m.clone(), v);
        }
        dados.push(por_loja);
    }
    // Lojas equivalentes sao decididas so com os produtos desta rodada (a agenda checa
    // parte deles por vez), entao o agrupamento pode variar entre rodadas. Aceito: ele so
    // junta linhas na tela e nas notas; no banco cada loja e gravada separada.
    let refs: Vec<&HashMap<String, PorLoja>> = dados.iter().collect();
    let grupos = grupos_equivalentes(&lojas, &ext, &refs);
    let ctx = Contexto {
        ids_lojas: &ids,
        nomes: &nomes,
    };
    let produtos = ativos
        .iter()
        .zip(&dados)
        .map(|(p, por_loja)| {
            let bc = p.barcode.clone().unwrap_or_default();
            let resumo = resumir(&lojas, p.medida, por_loja, &grupos);
            let mut est = estado.publicado.get(&bc).cloned().unwrap_or_default();
            let anterior = est.menor.flatten();
            let sumido_antes = est.menor == Some(None);
            let decisao = processar(&mut est, &resumo, p.alvo, &ctx);
            ResultadoProduto {
                nome: p.nome.clone(),
                barcode: bc,
                resumo,
                decisao,
                anterior,
                sumido_antes,
                estado: est,
            }
        })
        .collect();
    Ok(Relatorio {
        avisos,
        sem_codigo,
        lojas,
        grupos,
        produtos,
        etapas,
        tempo: inicio.elapsed(),
        origem,
        ext,
        gravado: None,
    })
}

fn reais_ou_traco(c: Option<i64>) -> String {
    c.map(reais).unwrap_or_else(|| "-".to_string())
}

fn ajustar(s: &str, n: usize) -> String {
    let corte: String = s.chars().take(n).collect();
    let falta = n.saturating_sub(corte.chars().count());
    format!("{corte}{}", " ".repeat(falta))
}

fn numero_curto(v: f64) -> String {
    let s = format!("{v}");
    s.strip_suffix(".0").unwrap_or(&s).replace('.', ",")
}

/// Tabela de precos por loja, como a do --diagnostico.
fn tabela(r: &Resumo) -> Vec<String> {
    let un = r.medida.map(|m| m.unidade.sigla()).unwrap_or("un");
    let mut out = vec![format!(
        "    {} {:>8} {:>8} {:>9} {:>7}",
        ajustar("loja", 52),
        "de",
        "por",
        format!("R$/{un}"),
        "estoque"
    )];
    for l in &r.linhas {
        let nome = ajustar(&l.nome, 52);
        let Some(h) = &l.hit else {
            out.push(format!(
                "    {nome}  {}",
                if l.falha {
                    "sem resposta"
                } else {
                    "sem o produto"
                }
            ));
            continue;
        };
        let est = h.estoque.map(numero_curto).unwrap_or_else(|| "-".into());
        if r.por_unidade.is_some() {
            let fim = if l.sem_medida {
                "  [medida desconhecida]"
            } else if l.disp {
                ""
            } else {
                "  [sem estoque]"
            };
            let med = l
                .medida
                .map(|m| format!("{} {}", numero_curto(m.valor), m.unidade.sigla()))
                .unwrap_or("-".into());
            out.push(format!(
                "    {nome} {:>8} {:>8} {:>9} {:>7}  ({med}){fim}",
                reais_ou_traco(l.de_emb),
                reais_ou_traco(l.por_emb),
                reais_ou_traco(l.por),
                est
            ));
            continue;
        }
        let pu = match (l.por, r.medida) {
            (Some(p), Some(m)) if m.valor > 0.0 => Some(centavos(p as f64 / 100.0 / m.valor)),
            _ => None,
        };
        out.push(format!(
            "    {nome} {:>8} {:>8} {:>9} {:>7}{}",
            reais_ou_traco(l.de),
            reais_ou_traco(l.por),
            reais_ou_traco(pu),
            est,
            if l.disp { "" } else { "  [sem estoque]" }
        ));
    }
    out
}

pub fn em_texto(r: &Relatorio) -> String {
    let mut o: Vec<String> = Vec::new();
    o.push(format!(
        "monitor-precos {} - checagem ({})",
        env!("CARGO_PKG_VERSION"),
        match r.gravado {
            Some(id) => format!("gravado no banco: checagem {id}"),
            None => "nada é gravado".to_string(),
        }
    ));
    o.push(format!("origem: {}", r.origem));
    for a in &r.avisos {
        o.push(format!("  aviso: {a}"));
    }
    for n in &r.sem_codigo {
        o.push(format!("  sem código: {n} (fora da fase 1)"));
    }
    for g in &r.grupos {
        let nomes: Vec<String> = g
            .iter()
            .filter_map(|m| r.lojas.iter().find(|l| &l.id == m).map(|l| l.nome.clone()))
            .collect();
        o.push(format!("  equivalentes: {}", nomes.join(" = ")));
    }
    for p in &r.produtos {
        o.push(String::new());
        o.push(format!("  {}  (barcode {})", p.nome, p.barcode));
        o.extend(tabela(&p.resumo));
        for c in &p.resumo.camps {
            o.push(format!(
                "    campanha: {} ({}, {} a {})",
                c.campanha.titulo,
                c.loja,
                c.campanha.inicio.as_deref().unwrap_or("?"),
                c.campanha.fim.as_deref().unwrap_or("?")
            ));
        }
        let sufixo = p
            .resumo
            .por_unidade
            .map(|u| format!("/{}", u.sigla()))
            .unwrap_or_default();
        o.push(format!(
            "    menor: R$ {}{} | último avisado: {} | link: {}",
            reais_ou_traco(p.resumo.menor),
            sufixo,
            p.anterior
                .map(|a| format!("R$ {}", reais(a)))
                .unwrap_or_else(|| "-".into()),
            p.resumo.link
        ));
        let mut linha = format!("    nesta checagem: {}", texto_motivo(p.decisao.motivo));
        if p.decisao.abaixo_do_alvo {
            linha.push_str(" · abaixo do alvo");
        }
        o.push(linha);
        if let Some(n) = &p.decisao.nota {
            o.push(format!("    nota: {n}"));
        }
    }
    o.push(String::new());
    o.push(format!(
        "Resumo: {} produtos, modo {}, {} pedidos ({} repetidos, {} com erro), {:.2} s",
        r.produtos.len(),
        r.etapas.modos.join("+"),
        r.etapas.pedidos,
        r.etapas.repetidas,
        r.etapas.erros,
        r.tempo.as_secs_f64()
    ));
    o.join("\n")
}

fn aviso_json(a: &TipoAviso) -> Value {
    match a {
        TipoAviso::Preco { anterior, novo } => {
            json!({"tipo": "preco", "anterior": anterior, "novo": novo})
        }
        TipoAviso::CampanhaNova { titulos } => json!({"tipo": "campanha", "titulos": titulos}),
        TipoAviso::Sumido { checagens } => json!({"tipo": "sumido", "checagens": checagens}),
    }
}

pub fn em_json(r: &Relatorio) -> Value {
    let produtos: Vec<Value> = r
        .produtos
        .iter()
        .map(|p| {
            let linhas: Vec<Value> = p
                .resumo
                .linhas
                .iter()
                .map(|l| {
                    let situacao = if l.falha {
                        "sem_resposta"
                    } else if l.hit.is_none() {
                        "sem_produto"
                    } else if l.disp {
                        "ok"
                    } else {
                        "sem_estoque"
                    };
                    json!({"lojas": l.ids, "nome": l.nome, "situacao": situacao, "por": l.por, "de": l.de,
                           "por_emb": l.por_emb, "estoque": l.hit.as_ref().and_then(|h| h.estoque)})
                })
                .collect();
            json!({
                "nome": p.nome, "barcode": p.barcode, "menor": p.resumo.menor,
                "por_unidade": p.resumo.por_unidade.map(Unidade::sigla), "anterior": p.anterior,
                "mais_baratas": p.resumo.mais_baratas.iter().map(|&i| &p.resumo.linhas[i].nome).collect::<Vec<_>>(),
                "link": p.resumo.link, "motivo": chave_motivo(p.decisao.motivo),
                "avisos": p.decisao.avisos.iter().map(aviso_json).collect::<Vec<_>>(),
                "abaixo_do_alvo": p.decisao.abaixo_do_alvo, "nota": p.decisao.nota,
                "campanhas": p.resumo.camps.iter().map(|c| json!({"id": c.campanha.id, "titulo": c.campanha.titulo, "lojas": c.ids})).collect::<Vec<_>>(),
                "linhas": linhas,
            })
        })
        .collect();
    json!({
        "origem": r.origem, "avisos": r.avisos, "sem_codigo": r.sem_codigo, "grupos": r.grupos,
        "modos": r.etapas.modos, "pedidos": r.etapas.pedidos, "repetidas": r.etapas.repetidas,
        "erros": r.etapas.erros, "tempo_s": r.tempo.as_secs_f64(), "produtos": produtos,
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use dados::{Banco, LojaDb, ProdutoDb, Situacao};

    struct Pasta(PathBuf);
    impl Pasta {
        fn nova(nome: &str) -> Pasta {
            let p =
                std::env::temp_dir().join(format!("monitor-checar-{}-{nome}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Pasta(p)
        }
        fn gravar(&self, nome: &str, v: &Value) -> PathBuf {
            let p = self.0.join(nome);
            std::fs::write(&p, v.to_string()).unwrap();
            p
        }
    }
    impl Drop for Pasta {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn hit(m: &str, bc: &str, por: f64, est: i64) -> Value {
        json!({"market_id": m, "barcode": bc, "price": 10.0, "sale_price": por, "amount_in_stock": est,
               "measure": 2, "measure_type": "L", "for_sale": true, "is_active": true, "objectID": "o1",
               "name": "Produto", "campaignsData": {}})
    }

    fn cenario(p: &Pasta, com_estado: bool) -> Opcoes {
        let config = p.gravar("_config.json", &json!({
            "lojas": [{"market_id": "m0", "nome": "Loja 0"}, {"market_id": "m1", "nome": "Loja 1"},
                      {"market_id": "m2", "nome": "Loja 2", "ativo": false}],
            "produtos": [{"nome": "Coca", "barcode": "111"}, {"nome": "Leite", "barcode": "222", "alvo": 8.0},
                         {"nome": "Sumido", "barcode": "333"},
                         {"nome": "Sem codigo", "busca": "x", "palavras": ["x"]},
                         {"nome": "Pausado", "barcode": "444", "ativo": false}]}));
        let arquivo = p.gravar(
            "respostas.json",
            &json!({"respostas": [{"json": {"results": [
            {"hits": [hit("m0", "111", 8.5, 5), hit("m1", "111", 9.0, 5)]},
            {"hits": [hit("m0", "222", 7.5, 5), hit("m1", "222", 7.5, 0)]}]}}]}),
        );
        let estado = com_estado.then(|| p.gravar("_estado.json", &json!({"publicado": {
            "111": {"menor": 900, "precos": {"m0": 900, "m1": 900}, "camps": [], "lojas": ["m0", "m1"]}}})));
        Opcoes {
            config: Some(config),
            banco: None,
            estado,
            local: None,
            arquivo: Some(arquivo),
            json: false,
            ..Opcoes::default()
        }
    }

    #[test]
    fn checar_com_arquivo_e_estado() {
        let p = Pasta::nova("a");
        let r = checar(&cenario(&p, true)).unwrap();
        assert_eq!(
            r.lojas.iter().map(|l| l.id.as_str()).collect::<Vec<_>>(),
            vec!["m0", "m1"]
        );
        assert_eq!(r.sem_codigo, vec!["Sem codigo"]);
        assert_eq!(r.produtos.len(), 3);
        let coca = &r.produtos[0];
        assert_eq!(
            (coca.decisao.motivo, coca.anterior),
            (Motivo::Mudou, Some(900))
        );
        assert_eq!(
            coca.decisao.avisos,
            vec![TipoAviso::Preco {
                anterior: Some(900),
                novo: 850
            }]
        );
        let leite = &r.produtos[1];
        assert_eq!(leite.decisao.motivo, Motivo::Novo);
        assert!(leite.decisao.abaixo_do_alvo);
        assert_eq!(leite.resumo.mais_baratas.len(), 1);
        assert_eq!(r.produtos[2].decisao.motivo, Motivo::Sumido);
        let t = em_texto(&r);
        assert!(t.contains("Coca  (barcode 111)"), "{t}");
        assert!(
            t.contains("menor: R$ 8,50 | último avisado: R$ 9,00"),
            "{t}"
        );
        assert!(
            t.contains("nesta checagem: aviso novo (menor preço mudou ou campanha nova)"),
            "{t}"
        );
        assert!(t.contains("sem o produto"), "{t}");
        assert!(t.contains("[sem estoque]"), "{t}");
        let j = em_json(&r);
        assert_eq!(j["produtos"][0]["motivo"], "mudou");
        assert_eq!(j["produtos"][0]["menor"], 850);
        assert_eq!(j["produtos"][1]["abaixo_do_alvo"], true);
    }

    #[test]
    fn sem_estado_todos_sao_novos_com_aviso() {
        let p = Pasta::nova("b");
        let mut op = cenario(&p, false);
        op.estado = Some(p.0.join("_estado.json"));
        let r = checar(&op).unwrap();
        assert!(r.avisos.iter().any(|a| a.contains("estado não encontrado")));
        assert_eq!(r.produtos[0].decisao.motivo, Motivo::Novo);
    }

    #[test]
    fn config_invalida_e_erro() {
        let p = Pasta::nova("c");
        let config = p.gravar("_config.json", &json!({"lojas": [], "produtos": []}));
        assert!(
            checar(&Opcoes {
                config: Some(config),
                ..Opcoes::default()
            })
            .is_err()
        );
    }

    fn banco_semeado(p: &Pasta) -> PathBuf {
        let caminho = p.0.join("dados").join("m.db");
        let mut b = Banco::abrir(&caminho).unwrap();
        let loja = |id: &str| LojaDb {
            market_id: id.into(),
            nome: format!("Loja {id}"),
            ativa: true,
            ext: None,
        };
        b.salvar_lojas(&[loja("m0"), loja("m1")]).unwrap();
        let prod = |bc: &str, nome: &str| ProdutoDb {
            barcode: bc.into(),
            nome: nome.into(),
            medida: None,
            alvo: None,
            ativo: true,
        };
        b.salvar_produtos(&[
            prod("111", "Coca"),
            prod("222", "Leite"),
            prod("333", "Sumido"),
        ])
        .unwrap();
        caminho
    }

    #[test]
    fn checar_com_banco_grava_e_a_segunda_e_igual() {
        let p = Pasta::nova("d");
        let mut op = cenario(&p, false);
        op.config = None;
        op.banco = Some(banco_semeado(&p));
        let r = checar(&op).unwrap();
        assert!(r.gravado.is_some());
        assert_eq!(r.produtos[0].decisao.motivo, Motivo::Novo);
        let t = em_texto(&r);
        assert!(t.contains("gravado no banco"), "{t}");
        let b = Banco::abrir(op.banco.as_ref().unwrap()).unwrap();
        assert_eq!(b.contar("checagens").unwrap(), 1);
        assert_eq!(b.contar("resultados").unwrap(), 3);
        assert_eq!(b.contar("avisos").unwrap(), 2);
        assert_eq!(b.estados().unwrap()["111"].menor, Some(Some(850)));
        let precos = b.precos_da_checagem(1, "222").unwrap();
        assert_eq!(
            precos.iter().map(|x| x.situacao).collect::<Vec<_>>(),
            [Some(Situacao::Ok), Some(Situacao::SemEstoque)]
        );
        let sumido = b.precos_da_checagem(1, "333").unwrap();
        assert!(
            sumido
                .iter()
                .all(|x| x.situacao == Some(Situacao::SemProduto))
        );
        drop(b);
        let r = checar(&op).unwrap();
        assert_eq!(r.produtos[0].decisao.motivo, Motivo::Igual);
        assert_eq!(r.produtos[0].anterior, Some(850));
    }

    #[test]
    fn avisos_dizem_loja_alvo_volta_e_falta_do_produto() {
        let p = Pasta::nova("textos");
        let mut op = cenario(&p, false);
        op.config = None;
        let banco = banco_semeado(&p);
        op.banco = Some(banco.clone());
        let responder = |op: &mut Opcoes, hits: Value| {
            let r = json!({"respostas": [{"json": {"results": [{"hits": hits}]}}]});
            op.arquivo = Some(p.gravar("respostas.json", &r));
            op.so = Some(vec!["111".into()]);
            checar(op).unwrap();
            let b = Banco::abrir(&banco).unwrap();
            let v = b.avisos(false, 50).unwrap();
            v.first().map(|a| a.texto.clone()).unwrap_or_default()
        };
        {
            let mut b = Banco::abrir(&banco).unwrap();
            let mut pr = b.produtos().unwrap().remove(0);
            pr.alvo = Some(800);
            b.editar_produto(&pr, None).unwrap();
        }
        let dois = |a: f64, b: f64| json!([hit("m0", "111", a, 5), hit("m1", "111", b, 5)]);
        assert_eq!(
            responder(&mut op, dois(8.5, 9.0)),
            "Primeiro preço: R$ 8,50 · Loja m0"
        );
        assert_eq!(
            responder(&mut op, dois(7.5, 7.5)),
            "R$ 8,50 → R$ 7,50 · Loja m0 +1 · abaixo do alvo"
        );
        // medidas diferentes: o preco vai por litro
        let mut litro = hit("m1", "111", 6.0, 5);
        litro["measure"] = json!(1);
        let t = responder(&mut op, json!([hit("m0", "111", 9.0, 5), litro.clone()]));
        assert!(
            t.starts_with("R$ 8,50 → "),
            "so a base mudou: sem aviso ({t})"
        );
        let t = responder(&mut op, json!([hit("m0", "111", 8.0, 5), litro]));
        assert!(t.starts_with("R$ 4,50 → R$ 4,00/L · Loja m0"), "{t}");
        // ninguem tem o produto por 3 checagens, e depois volta
        responder(&mut op, json!([]));
        responder(&mut op, json!([]));
        assert_eq!(
            responder(&mut op, json!([])),
            "nenhuma loja tem o produto há 3 checagens"
        );
        assert_eq!(
            responder(&mut op, dois(9.0, 9.5)),
            "Voltou ao estoque por R$ 9,00 · Loja m0"
        );
        // loja desmarcada: a nota diz que o menor preco pode ter mudado por isso
        {
            let mut b = Banco::abrir(&banco).unwrap();
            let mut l = b.lojas().unwrap();
            l[0].ativa = false;
            b.salvar_lojas(&l).unwrap();
        }
        let t = responder(&mut op, dois(9.0, 9.5));
        assert!(
            t.starts_with("R$ 9,00 → R$ 9,50 · Loja m1 · Lojas monitoradas alteradas"),
            "{t}"
        );
    }

    #[test]
    fn banco_vazio_pede_importar() {
        let p = Pasta::nova("e");
        let op = Opcoes {
            banco: Some(p.0.join("vazio.db")),
            ..Opcoes::default()
        };
        let e = checar(&op).unwrap_err();
        assert!(e.contains("--importar"), "{e}");
    }

    #[test]
    fn todos_os_motivos_tem_texto() {
        for m in [
            Motivo::Novo,
            Motivo::Mudou,
            Motivo::Igual,
            Motivo::Sumido,
            Motivo::AvisoSumido,
            Motivo::SemDados,
            Motivo::Estreia,
            Motivo::Parcial,
        ] {
            assert!(!texto_motivo(m).is_empty());
        }
    }
}
