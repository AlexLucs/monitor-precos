//! Ligacao do app com o banco: checagem gravada, importacao do Python e resumo.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use dados::importar::{Importacao, MARCA_CAMP, MARCA_ITEM, importar};
use dados::{
    AvisoGravar, Banco, CampanhaGravar, LojaDb, NovaChecagem, Origem, PrecoGravar, ProdutoDb,
    ResultadoGravar, Situacao,
};
use mateus::lojas::Local;
use nucleo::decisao::TipoAviso;
use nucleo::valores::reais;
use serde_json::Value;

use crate::checar::{Entrada, Opcoes, Relatorio, ResultadoProduto, calcular, chave_motivo};
use crate::config::{
    Config, Estado, LojaCfg, ProdutoCfg, ler_config, ler_estado, ler_json, resolver_local,
};

/// Nome do arquivo do banco; a pasta vem de `pasta_dados`.
pub const ARQUIVO_BANCO: &str = "monitor-precos.db";
pub const NOME_PASTA: &str = "Monitor de Preços";

/// Pasta do .exe.
pub fn pasta_exe() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
        .unwrap_or_default()
}

/// Pasta dos dados: `dados` ao lado do .exe se ela existir (modo portatil, como
/// C:\exemplo) ou se nao houver LOCALAPPDATA; senao %LOCALAPPDATA%\Monitor de Precos.
pub fn pasta_dados(exe: &Path, local_appdata: Option<&Path>) -> PathBuf {
    let portatil = exe.join("dados");
    match local_appdata {
        Some(l) if !portatil.is_dir() => l.join(NOME_PASTA),
        _ => portatil,
    }
}

/// Instalado pelo instalador (tem o desinstalador do Inno Setup ao lado).
pub fn instalado() -> bool {
    pasta_exe().join("unins000.exe").is_file()
}

pub fn caminho_padrao() -> PathBuf {
    let l = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    pasta_dados(&pasta_exe(), l.as_deref()).join(ARQUIVO_BANCO)
}

/// Hora local com fuso, ex.: 2026-12-16T08:00:03-03:00.
pub fn agora() -> String {
    chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
}

fn caminho(op: &Option<PathBuf>) -> PathBuf {
    op.clone().unwrap_or_else(caminho_padrao)
}

pub(crate) fn checar_no_banco(op: &Opcoes, inicio: Instant) -> Result<Relatorio, String> {
    let arquivo_banco = caminho(&op.banco);
    let mut banco = Banco::abrir(&arquivo_banco)?;
    if let Some(l) = &op.local {
        let l = resolver_local(l)?;
        banco.salvar_local(&dados::Local {
            latitude: l.latitude,
            longitude: l.longitude,
            codigo_ibge: l.codigo_ibge,
        })?;
    }
    let lojas = banco.lojas()?;
    let mut produtos = banco.produtos()?;
    if let Some(so) = &op.so {
        produtos.retain(|p| so.contains(&p.barcode));
    }
    if produtos.is_empty() && op.so.is_some() {
        return Err("nenhum produto para checar".into());
    }
    if produtos.is_empty() {
        return Err(format!(
            "banco sem produtos ({}): rode antes monitor-precos --importar <pasta do script Python>",
            arquivo_banco.display()
        ));
    }
    if !lojas.iter().any(|l| l.ativa) {
        return Err("nenhuma loja ativa: escolha as lojas na tela Lojas".into());
    }
    let cfg = Config {
        lojas: lojas
            .iter()
            .map(|l| LojaCfg {
                market_id: l.market_id.clone(),
                nome: l.nome.clone(),
                ativo: l.ativa,
            })
            .collect(),
        produtos: produtos
            .iter()
            .map(|p| ProdutoCfg {
                nome: p.nome.clone(),
                barcode: Some(p.barcode.clone()),
                medida: p.medida,
                alvo: p.alvo,
                ativo: p.ativo,
            })
            .collect(),
    };
    let estado = Estado {
        publicado: banco.estados()?,
        lojas_ext: lojas
            .iter()
            .filter_map(|l| l.ext.clone().map(|e| (l.market_id.clone(), e)))
            .collect(),
    };
    let local = banco.local()?.map(|l| Local {
        latitude: l.latitude,
        longitude: l.longitude,
        codigo_ibge: l.codigo_ibge,
    });
    let renovar_ext = match &local {
        Some(l) if op.arquivo.is_none() => {
            marcar_lojas_ext(&banco, l, &cfg.lojas, chrono::Local::now().timestamp())?
        }
        _ => false,
    };
    let comeco = agora();
    let mut r = calcular(
        Entrada {
            cfg,
            estado,
            local,
            renovar_ext,
            avisos: vec![format!("banco: {}", arquivo_banco.display())],
        },
        op,
        inicio,
    )?;
    if renovar_ext {
        banco.salvar_ext(&r.ext)?;
    }
    let nova = nova_checagem(&r, comeco, agora(), op.agenda);
    r.gravado = Some(banco.gravar_checagem(&nova)?);
    for p in &r.produtos {
        if let Some(f) = &p.resumo.foto {
            banco.salvar_foto(&p.barcode, f)?;
        }
    }
    Ok(r)
}

/// Quando os codigos das lojas (external_code) foram pedidos e para quais lojas e CEP:
/// "<unix> <resumo>".
const META_LOJAS_EXT: &str = "lojas_ext_pedido";
const DIA_S: i64 = 24 * 3600;

/// Os codigos das lojas quase nunca mudam: o pedido a API sai uma vez por dia, ou antes se
/// as lojas ativas ou a localizacao mudarem. Fica marcado no banco (vale depois de
/// reiniciar) e antes do pedido: uma falha tambem conta, e ate la valem os codigos guardados.
fn marcar_lojas_ext(b: &Banco, l: &Local, lojas: &[LojaCfg], agora: i64) -> Result<bool, String> {
    let mut ids: Vec<&str> = lojas
        .iter()
        .filter(|l| l.ativo)
        .map(|l| l.market_id.as_str())
        .collect();
    ids.sort_unstable();
    let resumo = nucleo::valores::fnv1a(&format!(
        "{};{};{};{}",
        l.latitude,
        l.longitude,
        l.codigo_ibge,
        ids.join(",")
    ));
    let resumo = format!("{resumo:016x}");
    let gravado = b.meta(META_LOJAS_EXT)?.unwrap_or_default();
    if let Some((quando, r)) = gravado.split_once(' ')
        && r == resumo
        // relogio atrasado (diferenca negativa) nao conta como vencido por mais de um dia
        && quando.parse::<i64>().is_ok_and(|q| (agora - q).abs() < DIA_S)
    {
        return Ok(false);
    }
    b.gravar_meta(META_LOJAS_EXT, &format!("{agora} {resumo}"))?;
    Ok(true)
}

/// "Loja A" ou "Loja A +2": lojas com o menor preco.
fn lojas_do_menor(r: &nucleo::resumo::Resumo) -> Option<String> {
    let nomes: Vec<&str> = r
        .mais_baratas
        .iter()
        .filter_map(|&i| r.linhas.get(i))
        // lojas equivalentes vem numa linha so, "A = B"
        .flat_map(|l| l.nome.split(" = "))
        .collect();
    match nomes.as_slice() {
        [] => None,
        [uma] => Some(uma.to_string()),
        [primeira, resto @ ..] => Some(format!("{primeira} +{}", resto.len())),
    }
}

/// Texto do aviso: a mudanca primeiro e, depois de " · ", loja, alvo e nota. A tela Avisos
/// separa as partes por esse sinal.
fn texto_aviso(a: &TipoAviso, p: &ResultadoProduto) -> AvisoGravar {
    let un = p
        .resumo
        .por_unidade
        .map(|u| format!("/{}", u.sigla()))
        .unwrap_or_default();
    let nota = p.decisao.nota.clone();
    match a {
        TipoAviso::Preco { anterior, novo } => {
            let novo_t = format!("R$ {}{un}", reais(*novo));
            let mudanca = match anterior {
                Some(a) => format!("R$ {} → {novo_t}", reais(*a)),
                None if p.sumido_antes => format!("Voltou ao estoque por {novo_t}"),
                None => format!("Primeiro preço: {novo_t}"),
            };
            let alvo = p.decisao.abaixo_do_alvo.then(|| "abaixo do alvo".into());
            let partes: Vec<String> = [Some(mudanca), lojas_do_menor(&p.resumo), alvo, nota]
                .into_iter()
                .flatten()
                .collect();
            AvisoGravar {
                tipo: "preco".into(),
                anterior: *anterior,
                novo: Some(*novo),
                texto: partes.join(" · "),
            }
        }
        TipoAviso::CampanhaNova { titulos } => {
            // com mudanca de preco junto, a nota ja vai no aviso dela
            let so_campanha = !p
                .decisao
                .avisos
                .iter()
                .any(|a| matches!(a, TipoAviso::Preco { .. }));
            let mut texto = format!("Campanha: {}", titulos.join(" / "));
            if let Some(n) = nota.filter(|_| so_campanha) {
                texto.push_str(&format!(" · {n}"));
            }
            AvisoGravar {
                tipo: "campanha".into(),
                anterior: None,
                novo: None,
                texto,
            }
        }
        TipoAviso::Sumido { checagens } => {
            let nenhuma_tem = p.resumo.linhas.iter().all(|l| l.hit.is_none() && !l.falha);
            AvisoGravar {
                tipo: "sumido".into(),
                anterior: None,
                novo: None,
                texto: if nenhuma_tem {
                    format!("nenhuma loja tem o produto há {checagens} checagens")
                } else {
                    format!("sem estoque em todas as lojas há {checagens} checagens")
                },
            }
        }
    }
}

fn resultado(p: &ResultadoProduto) -> ResultadoGravar {
    let r = &p.resumo;
    let por_unidade = r.por_unidade.is_some();
    let mut precos = Vec::new();
    for l in &r.linhas {
        let situacao = if l.falha {
            Situacao::SemResposta
        } else if l.hit.is_none() {
            Situacao::SemProduto
        } else if l.disp {
            Situacao::Ok
        } else {
            Situacao::SemEstoque
        };
        for id in &l.ids {
            let h = l.hit.as_ref();
            precos.push(PrecoGravar {
                market_id: id.clone(),
                situacao: Some(situacao),
                por: if por_unidade { l.por_emb } else { l.por },
                de: if por_unidade { l.de_emb } else { l.de },
                por_cmp: l.por,
                estoque: h.and_then(|h| h.estoque),
                porcao_g: h.and_then(|h| h.porcao_g),
                object_id: h.and_then(|h| h.object_id.clone()),
            });
        }
    }
    let campanhas = r
        .camps
        .iter()
        .flat_map(|c| {
            c.ids.iter().map(|m| CampanhaGravar {
                id: c.campanha.id.clone(),
                market_id: m.clone(),
                titulo: c.campanha.titulo.clone(),
                inicio: c.campanha.inicio.clone(),
                fim: c.campanha.fim.clone(),
            })
        })
        .collect();
    let avisos: Vec<AvisoGravar> = p.decisao.avisos.iter().map(|a| texto_aviso(a, p)).collect();
    let mut marcas = 0;
    if !avisos.is_empty() {
        marcas |= MARCA_ITEM;
    }
    if !r.camps.is_empty() {
        marcas |= MARCA_CAMP;
    }
    ResultadoGravar {
        barcode: p.barcode.clone(),
        menor: r.menor,
        de: r
            .mais_baratas
            .first()
            .and_then(|&i| r.linhas.get(i))
            .and_then(|l| l.de),
        por_unidade: None,
        motivo: chave_motivo(p.decisao.motivo).into(),
        marcas,
        precos,
        campanhas,
        avisos,
        estado: Some(p.estado.clone()),
        // sem preco nao ha base: nao muda a unidade em que o historico aparece
        base: r.menor.map(|_| r.por_unidade.into()),
    }
}

fn nova_checagem(r: &Relatorio, inicio: String, fim: String, agenda: bool) -> NovaChecagem {
    NovaChecagem {
        inicio,
        fim,
        origem: if agenda {
            Origem::Agenda
        } else {
            Origem::Manual
        },
        modo: r.etapas.modos.join("+"),
        pedidos: r.etapas.pedidos as u32,
        repetidos: r.etapas.repetidas as u32,
        erros: r.etapas.erros as u32,
        resultados: r.produtos.iter().map(resultado).collect(),
    }
}

/// Acha na pasta o unico arquivo que termina com o sufixo dado.
fn achar(pasta: &Path, sufixo: &str) -> Result<Option<PathBuf>, String> {
    let mut achados: Vec<PathBuf> = std::fs::read_dir(pasta)
        .map_err(|e| format!("{}: {e}", pasta.display()))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with(sufixo))
        })
        .collect();
    achados.sort();
    match achados.len() {
        0 => Ok(None),
        1 => Ok(achados.pop()),
        _ => Err(format!(
            "mais de um arquivo terminado em {sufixo} em {}: {}",
            pasta.display(),
            achados
                .iter()
                .filter_map(|p| p.file_name().and_then(|n| n.to_str()))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

/// --importar <pasta>: le config, estado e historicos do Python e grava no banco (uma vez).
pub fn importar_pasta(pasta: &Path, banco: &Option<PathBuf>) -> Result<String, String> {
    let config = achar(pasta, "_config.json")?.ok_or(format!(
        "nenhum arquivo terminado em _config.json em {}",
        pasta.display()
    ))?;
    let cfg = ler_config(&config)?;
    let bruto = ler_json(&config)?;
    let mut nomes_anteriores: HashMap<String, Vec<String>> = HashMap::new();
    for l in bruto
        .get("lojas")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let (Some(m), Some(n)) = (
            l.get("market_id").and_then(Value::as_str),
            l.get("nomes_anteriores").and_then(Value::as_array),
        ) {
            nomes_anteriores.insert(
                m.trim().to_string(),
                n.iter()
                    .filter_map(Value::as_str)
                    .map(String::from)
                    .collect(),
            );
        }
    }
    let mut avisos = vec![format!("configuração: {}", config.display())];
    let (estado, aviso) = match achar(pasta, "_estado.json")? {
        Some(e) => {
            avisos.push(format!("estado: {}", e.display()));
            ler_estado(&e)
        }
        None => (Estado::default(), Some("sem _estado.json".to_string())),
    };
    avisos.extend(aviso);
    let mut historicos = Vec::new();
    for suf in ["_historico.json", "_historico_arquivo.json"] {
        match achar(pasta, suf)? {
            Some(h) => {
                historicos.push(ler_json(&h)?);
                avisos.push(format!("histórico: {}", h.display()));
            }
            None => avisos.push(format!("sem {suf}")),
        }
    }
    let sem_codigo: Vec<String> = cfg
        .produtos
        .iter()
        .filter(|p| p.barcode.is_none())
        .map(|p| p.nome.clone())
        .collect();
    let imp = Importacao {
        lojas: cfg
            .lojas
            .iter()
            .map(|l| LojaDb {
                market_id: l.market_id.clone(),
                nome: l.nome.clone(),
                ativa: l.ativo,
                ext: None,
            })
            .collect(),
        nomes_anteriores,
        produtos: cfg
            .produtos
            .iter()
            .filter_map(|p| {
                p.barcode.as_ref().map(|bc| ProdutoDb {
                    barcode: bc.clone(),
                    nome: p.nome.clone(),
                    medida: p.medida,
                    alvo: p.alvo,
                    ativo: p.ativo,
                })
            })
            .collect(),
        estados: estado.publicado,
        ext: estado.lojas_ext,
        historicos,
        agora: agora(),
    };
    let arquivo_banco = caminho(banco);
    let mut b = Banco::abrir(&arquivo_banco)?;
    let r = importar(&mut b, &imp)?;
    let mut o: Vec<String> = avisos.iter().map(|a| format!("  {a}")).collect();
    o.insert(0, format!("importado para {}", arquivo_banco.display()));
    for n in &sem_codigo {
        o.push(format!("  sem código, não importado: {n}"));
    }
    o.push(format!(
        "  {} lojas, {} produtos ({} só no histórico, pausados), {} checagens, {} resultados, {} estados{}",
        r.lojas,
        r.produtos,
        r.produtos_so_historico,
        r.checagens,
        r.resultados,
        r.estados,
        if r.repetidos > 0 {
            format!(", {} pontos repetidos ignorados", r.repetidos)
        } else {
            String::new()
        }
    ));
    Ok(o.join("\n"))
}

/// --resumo: por produto, dias, checagens, menor e maior preco.
pub fn resumo(banco: &Option<PathBuf>) -> Result<String, String> {
    let arquivo_banco = caminho(banco);
    if !arquivo_banco.exists() {
        return Err(format!("banco não encontrado: {}", arquivo_banco.display()));
    }
    let b = Banco::abrir(&arquivo_banco)?;
    let rs = b.resumo()?;
    let mut o = vec![
        format!("banco: {}", arquivo_banco.display()),
        format!(
            "{:<36} {:>5} {:>9} {:>9} {:>9}  {:<16} {:<16}",
            "produto", "dias", "checagens", "menor", "maior", "primeira", "última"
        ),
    ];
    let r_ = |c: Option<i64>| c.map(reais).unwrap_or_else(|| "-".into());
    let curto = |s: &Option<String>| {
        s.as_deref()
            .map(|s| s.chars().take(16).collect::<String>())
            .unwrap_or_else(|| "-".into())
    };
    for r in &rs {
        let nome: String = r.nome.chars().take(36).collect();
        o.push(format!(
            "{:<36} {:>5} {:>9} {:>9} {:>9}  {:<16} {:<16}",
            nome,
            r.dias,
            r.checagens,
            r_(r.menor),
            r_(r.maior),
            curto(&r.primeiro),
            curto(&r.ultimo)
        ));
    }
    o.push(format!(
        "{} produtos, {} checagens, {} avisos",
        rs.len(),
        b.contar("checagens")?,
        b.contar("avisos")?
    ));
    Ok(o.join("\n"))
}

#[cfg(test)]
mod testes_pasta {
    use super::*;

    fn tmp(nome: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("mp-pasta-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).expect("tmp");
        p
    }

    #[test]
    fn portatil_quando_ha_dados_ao_lado() {
        let exe = tmp("exe");
        let l = tmp("local");
        assert_eq!(pasta_dados(&exe, Some(&l)), l.join(NOME_PASTA));
        assert_eq!(pasta_dados(&exe, None), exe.join("dados"));
        std::fs::create_dir_all(exe.join("dados")).expect("dados");
        assert_eq!(pasta_dados(&exe, Some(&l)), exe.join("dados"));
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn importar_pasta_do_python_e_resumo() {
        let pasta = std::env::temp_dir().join(format!("monitor-imp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).unwrap();
        let grava = |n: &str, v: Value| std::fs::write(pasta.join(n), v.to_string()).unwrap();
        grava(
            "x_py_config.json",
            json!({"lojas": [
            {"market_id": "a", "nome": "Loja A", "nomes_anteriores": ["Antiga A"]}],
            "produtos": [{"nome": "Coca", "barcode": "0001"},
                         {"nome": "Sem", "busca": "x", "palavras": ["x"]}]}),
        );
        // a copia "valida" nao pode ser confundida com a configuracao
        grava("x_py_config_valido.json", json!({}));
        grava(
            "x_py_estado.json",
            json!({"publicado": {"0001": {"menor": 999}}, "lojas_ext": {"a": "34"}}),
        );
        grava(
            "x_py_historico.json",
            json!({"lojas": [{"id": "a", "nome": "Antiga A"}], "produtos": {
            "0001": {"nome": "Coca", "dias": {"2026-11-05": {"checagens": [["08:00", 9.99, null, null, [0], 0, []]]}}}}}),
        );
        let banco = Some(pasta.join("b.db"));
        let t = importar_pasta(&pasta, &banco).unwrap();
        assert!(t.contains("1 lojas, 1 produtos"), "{t}");
        assert!(t.contains("sem código, não importado: Sem"), "{t}");
        assert!(t.contains("sem _historico_arquivo.json"), "{t}");
        let e = importar_pasta(&pasta, &banco).unwrap_err();
        assert!(e.contains("já foram importados"), "{e}");
        let r = resumo(&banco).unwrap();
        assert!(r.contains("Coca"), "{r}");
        assert!(r.contains("9,99"), "{r}");
        let b = Banco::abrir(banco.as_ref().unwrap()).unwrap();
        assert_eq!(b.lojas().unwrap()[0].ext.as_deref(), Some("34"));
        assert_eq!(b.nomes_anteriores("a").unwrap(), ["Antiga A"]);
        drop(b);
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn resumo_sem_banco_e_erro() {
        let e = resumo(&Some(PathBuf::from("/nao/existe.db"))).unwrap_err();
        assert!(e.contains("não encontrado"), "{e}");
    }

    #[test]
    fn codigos_das_lojas_sao_pedidos_uma_vez_por_dia() {
        let arq = std::env::temp_dir()
            .join(format!("mp-ext-{}", std::process::id()))
            .join("m.db");
        let local = |lat: f64| Local {
            latitude: lat,
            longitude: 2.0,
            codigo_ibge: "1".into(),
        };
        let lojas = |ids: &[(&str, bool)]| -> Vec<LojaCfg> {
            ids.iter()
                .map(|(m, ativo)| LojaCfg {
                    market_id: m.to_string(),
                    nome: m.to_string(),
                    ativo: *ativo,
                })
                .collect()
        };
        // o banco e reaberto a cada vez, como ao reiniciar o app
        let pede = |l: &Local, lj: &[LojaCfg], t: i64| {
            marcar_lojas_ext(&Banco::abrir(&arq).unwrap(), l, lj, t).unwrap()
        };
        let (l, a) = (local(1.0), lojas(&[("a", true), ("b", true)]));
        assert!(pede(&l, &a, 1000), "primeira vez");
        assert!(!pede(&l, &a, 1030));
        assert!(!pede(&l, &a, 1000 + DIA_S - 1));
        assert!(
            !pede(&l, &lojas(&[("b", true), ("a", true)]), 2000),
            "so a ordem"
        );
        assert!(pede(&l, &a, 1000 + DIA_S), "um dia depois");
        assert!(
            pede(&l, &lojas(&[("a", true), ("b", false)]), 1001 + DIA_S),
            "loja mudou"
        );
        assert!(!pede(&l, &lojas(&[("a", true)]), 1002 + DIA_S));
        assert!(
            pede(&local(1.5), &lojas(&[("a", true)]), 1003 + DIA_S),
            "CEP mudou"
        );
        let _ = std::fs::remove_dir_all(arq.parent().unwrap());
    }
}
