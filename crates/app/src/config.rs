//! Leitura (so leitura) do _config.json e do _estado.json do mateusmais_to_rss_v8.py
//! e do arquivo local com a localizacao do usuario.

use std::collections::HashMap;
use std::path::Path;

use mateus::lojas::Local;
use nucleo::decisao::EstadoProduto;
use nucleo::valores::{Medida, centavos, medida_base, normalizar};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct LojaCfg {
    pub market_id: String,
    pub nome: String,
    pub ativo: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProdutoCfg {
    pub nome: String,
    pub barcode: Option<String>,
    pub medida: Option<Medida>,
    /// Alvo em centavos.
    pub alvo: Option<i64>,
    pub ativo: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub lojas: Vec<LojaCfg>,
    pub produtos: Vec<ProdutoCfg>,
}

/// Estado anterior: publicado por barcode e external_code das lojas (cache do Python).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Estado {
    pub publicado: HashMap<String, EstadoProduto>,
    pub lojas_ext: HashMap<String, String>,
}

fn texto_cheio(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

pub(crate) fn ler_json(caminho: &Path) -> Result<Value, String> {
    let bytes = std::fs::read(caminho).map_err(|e| format!("{}: {e}", caminho.display()))?;
    let texto = String::from_utf8_lossy(&bytes);
    let texto = texto.strip_prefix('\u{feff}').unwrap_or(&texto);
    serde_json::from_str(texto).map_err(|e| format!("{}: JSON inválido ({e})", caminho.display()))
}

/// Le e valida a configuracao com as regras do validar_config do Python que afetam a checagem.
pub fn ler_config(caminho: &Path) -> Result<Config, String> {
    let cfg = ler_json(caminho)?;
    let Some(cfg) = cfg.as_object() else {
        return Err("a configuracao precisa ser um objeto JSON".into());
    };
    let mut erros: Vec<String> = Vec::new();
    let lojas = match cfg.get("lojas").and_then(Value::as_array) {
        Some(l) if !l.is_empty() => l.clone(),
        _ => {
            erros.push("lojas: precisa ser uma lista com pelo menos uma loja".into());
            vec![]
        }
    };
    let prods = match cfg.get("produtos").and_then(Value::as_array) {
        Some(p) => p.clone(),
        None => {
            erros.push("produtos: precisa ser uma lista".into());
            vec![]
        }
    };
    let mut saida_l: Vec<LojaCfg> = Vec::new();
    for (i, l) in lojas.iter().enumerate() {
        let onde = format!("lojas[{}]", i + 1);
        let Some(l) = l.as_object() else {
            erros.push(format!("{onde}: precisa ser um objeto"));
            continue;
        };
        let mid = texto_cheio(l.get("market_id"));
        let nome = texto_cheio(l.get("nome"));
        match &mid {
            None => erros.push(format!("{onde}.market_id: obrigatorio")),
            Some(m) if saida_l.iter().any(|x| &x.market_id == m) => {
                erros.push(format!("{onde}.market_id: repetido ({m})"))
            }
            _ => {}
        }
        match &nome {
            None => erros.push(format!("{onde}.nome: obrigatorio")),
            Some(n) if saida_l.iter().any(|x| normalizar(&x.nome) == normalizar(n)) => {
                erros.push(format!("{onde}.nome: repetido ({n})"))
            }
            _ => {}
        }
        let ativo = match l.get("ativo") {
            None => true,
            Some(Value::Bool(b)) => *b,
            Some(_) => {
                erros.push(format!("{onde}.ativo: precisa ser true ou false"));
                true
            }
        };
        if let (Some(market_id), Some(nome)) = (mid, nome) {
            saida_l.push(LojaCfg {
                market_id,
                nome,
                ativo,
            });
        }
    }
    if !lojas.is_empty() && !saida_l.iter().any(|l| l.ativo) {
        erros.push("lojas: pelo menos uma loja precisa estar ativa".into());
    }
    let mut saida_p: Vec<ProdutoCfg> = Vec::new();
    let mut nomes_p: Vec<String> = Vec::new();
    let mut bcs: Vec<String> = Vec::new();
    for (i, p) in prods.iter().enumerate() {
        let onde = format!("produtos[{}]", i + 1);
        let Some(p) = p.as_object() else {
            erros.push(format!("{onde}: precisa ser um objeto"));
            continue;
        };
        let nome = texto_cheio(p.get("nome"));
        match &nome {
            None => erros.push(format!("{onde}.nome: obrigatorio")),
            Some(n) if nomes_p.contains(&normalizar(n)) => {
                erros.push(format!("{onde}.nome: repetido ({n})"))
            }
            Some(n) => nomes_p.push(normalizar(n)),
        }
        let mut barcode = None;
        match p.get("barcode") {
            None | Some(Value::Null) => {}
            Some(Value::String(s)) if s.is_empty() => {}
            Some(Value::String(s))
                if !s.trim().is_empty() && s.trim().bytes().all(|b| b.is_ascii_digit()) =>
            {
                let bc = s.trim().to_string();
                if bcs.contains(&bc) {
                    erros.push(format!("{onde}.barcode: repetido ({s})"));
                } else {
                    bcs.push(bc.clone());
                    barcode = Some(bc);
                }
            }
            Some(_) => erros.push(format!(
                "{onde}.barcode: texto so com digitos, entre aspas (ex.: \"7894900701517\")"
            )),
        }
        if barcode.is_none() && !matches!(p.get("barcode"), Some(Value::String(s)) if !s.is_empty())
        {
            let palavras_ok = p
                .get("palavras")
                .and_then(Value::as_array)
                .is_some_and(|l| !l.is_empty());
            if texto_cheio(p.get("busca")).is_none() || !palavras_ok {
                erros.push(format!("{onde}: sem barcode, precisa de busca e palavras"));
            }
        }
        let medida = match p.get("medida") {
            None | Some(Value::Null) => None,
            Some(Value::Array(m)) if m.len() == 2 => {
                let r = m[1].as_str().and_then(|t| medida_base(&m[0], t));
                if r.is_none() {
                    erros.push(format!(
                        "{onde}.medida: [valor, unidade] (ex.: [2.0, \"L\"]) ou null"
                    ));
                }
                r
            }
            Some(_) => {
                erros.push(format!(
                    "{onde}.medida: [valor, unidade] (ex.: [2.0, \"L\"]) ou null"
                ));
                None
            }
        };
        let alvo = match p.get("alvo") {
            None | Some(Value::Null) => None,
            Some(v @ Value::Number(_)) if v.as_f64().is_some_and(|f| f > 0.0) => {
                v.as_f64().map(centavos)
            }
            Some(_) => {
                erros.push(format!("{onde}.alvo: numero positivo (ex.: 10.49) ou null"));
                None
            }
        };
        let ativo = match p.get("ativo") {
            None => true,
            Some(Value::Bool(b)) => *b,
            Some(_) => {
                erros.push(format!("{onde}.ativo: precisa ser true ou false"));
                true
            }
        };
        if let Some(nome) = nome {
            saida_p.push(ProdutoCfg {
                nome,
                barcode,
                medida,
                alvo,
                ativo,
            });
        }
    }
    if !erros.is_empty() {
        return Err(format!("configuração inválida: {}", erros.join("; ")));
    }
    Ok(Config {
        lojas: saida_l,
        produtos: saida_p,
    })
}

fn texto_ou_numero(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn estado_produto(v: &Value) -> EstadoProduto {
    let lista = |k: &str| -> Vec<String> {
        v.get(k)
            .and_then(Value::as_array)
            .map(|l| l.iter().filter_map(texto_ou_numero).collect())
            .unwrap_or_default()
    };
    EstadoProduto {
        menor: v.get("menor").map(Value::as_i64),
        precos: v
            .get("precos")
            .and_then(Value::as_object)
            .map(|o| {
                o.iter()
                    .filter_map(|(k, p)| p.as_i64().map(|p| (k.clone(), p)))
                    .collect()
            })
            .unwrap_or_default(),
        camps: lista("camps"),
        lojas: v
            .get("lojas")
            .and_then(Value::as_array)
            .map(|_| lista("lojas")),
        sumido: v.get("sumido").and_then(Value::as_u64).unwrap_or(0) as u32,
        aviso_sumido: v
            .get("aviso_sumido")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        espera: v.get("espera").and_then(Value::as_u64).unwrap_or(0) as u32,
        // o Python nao guarda a base de comparacao
        base: None,
    }
}

/// Estado do Python; ausente ou ilegivel vira vazio, com o aviso para a saida.
pub fn ler_estado(caminho: &Path) -> (Estado, Option<String>) {
    if !caminho.exists() {
        return (
            Estado::default(),
            Some(format!(
                "estado não encontrado ({}): primeira checagem",
                caminho.display()
            )),
        );
    }
    let v = match ler_json(caminho) {
        Ok(v) => v,
        Err(e) => {
            return (
                Estado::default(),
                Some(format!("estado ilegível, ignorado: {e}")),
            );
        }
    };
    let publicado = v
        .get("publicado")
        .and_then(Value::as_object)
        .map(|o| {
            o.iter()
                .map(|(bc, p)| (bc.clone(), estado_produto(p)))
                .collect()
        })
        .unwrap_or_default();
    let lojas_ext = v
        .get("lojas_ext")
        .and_then(Value::as_object)
        .map(|o| {
            o.iter()
                .filter_map(|(m, e)| texto_ou_numero(e).map(|e| (m.clone(), e)))
                .collect()
        })
        .unwrap_or_default();
    (
        Estado {
            publicado,
            lojas_ext,
        },
        None,
    )
}

/// --local: um CEP (8 digitos, consultado na AwesomeAPI) ou um arquivo local.json.
pub fn resolver_local(v: &Path) -> Result<Local, String> {
    let texto = v.to_string_lossy();
    match mateus::cep::normalizar_cep(&texto) {
        Ok(cep) => mateus::cep::local_por_cep(mateus::cep::API_CEP, &cep),
        Err(_) => ler_local(v),
    }
}

/// {"latitude": -1.5, "longitude": -40.2, "codigo_ibge": "123"}
pub fn ler_local(caminho: &Path) -> Result<Local, String> {
    let v = ler_json(caminho)?;
    let n = |k: &str| {
        v.get(k)
            .and_then(Value::as_f64)
            .ok_or(format!("local: \"{k}\" precisa ser número"))
    };
    Ok(Local {
        latitude: n("latitude")?,
        longitude: n("longitude")?,
        codigo_ibge: v
            .get("codigo_ibge")
            .and_then(texto_ou_numero)
            .ok_or("local: \"codigo_ibge\" obrigatório".to_string())?,
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use nucleo::valores::Unidade;
    use std::io::Write;

    fn arquivo(conteudo: &str) -> tempfile_simples::Arquivo {
        tempfile_simples::Arquivo::novo(conteudo)
    }

    /// Arquivo temporario sem dependencia externa.
    mod tempfile_simples {
        use super::*;
        pub struct Arquivo(pub std::path::PathBuf);
        impl Arquivo {
            pub fn novo(conteudo: &str) -> Self {
                static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
                let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let p = std::env::temp_dir()
                    .join(format!("monitor-teste-{}-{n}.json", std::process::id()));
                let mut f = std::fs::File::create(&p).unwrap();
                f.write_all(conteudo.as_bytes()).unwrap();
                Arquivo(p)
            }
        }
        impl Drop for Arquivo {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(&self.0);
            }
        }
    }

    #[test]
    fn config_valida() {
        let a = arquivo(
            r#"{"lojas": [{"market_id": "m0", "nome": "Loja 0"}, {"market_id": "m1", "nome": "Loja 1", "ativo": false}],
            "produtos": [{"nome": "Coca", "barcode": "0789", "medida": [2.0, "L"], "alvo": 9.5},
                         {"nome": "Sem codigo", "busca": "x", "palavras": ["x"]}]}"#,
        );
        let c = ler_config(&a.0).unwrap();
        assert_eq!(c.lojas.len(), 2);
        assert!(!c.lojas[1].ativo);
        assert_eq!(c.produtos[0].barcode.as_deref(), Some("0789"));
        assert_eq!(
            c.produtos[0].medida,
            Some(Medida {
                valor: 2.0,
                unidade: Unidade::L
            })
        );
        assert_eq!(c.produtos[0].alvo, Some(950));
        assert_eq!(c.produtos[1].barcode, None);
    }

    #[test]
    fn config_invalida_tem_o_texto_do_python() {
        let a = arquivo(
            r#"{"lojas": [{"market_id": "m0", "nome": "L"}], "produtos": [{"nome": "P", "barcode": "12a"}]}"#,
        );
        let e = ler_config(&a.0).unwrap_err();
        assert!(
            e.contains("produtos[1].barcode: texto so com digitos"),
            "{e}"
        );
        let a = arquivo(
            r#"{"lojas": [{"market_id": "m0", "nome": "L", "ativo": false}], "produtos": []}"#,
        );
        assert!(
            ler_config(&a.0)
                .unwrap_err()
                .contains("pelo menos uma loja precisa estar ativa")
        );
        let a = arquivo(
            r#"{"lojas": [{"market_id": "m0", "nome": "L"}], "produtos": [{"nome": "P", "barcode": "1", "alvo": -1}]}"#,
        );
        assert!(ler_config(&a.0).unwrap_err().contains("produtos[1].alvo"));
        let a = arquivo("nao e json");
        assert!(ler_config(&a.0).is_err());
    }

    #[test]
    fn estado_le_publicado_e_lojas_ext() {
        let a = arquivo(
            r#"{"publicado": {"111": {"menor": 900, "precos": {"m0": 900}, "camps": ["c1"], "lojas": ["m0"], "sumido": 1},
                                           "222": {"menor": null, "aviso_sumido": true}},
                            "lojas_ext": {"m0": 350, "m1": "34"}}"#,
        );
        let (e, aviso) = ler_estado(&a.0);
        assert!(aviso.is_none());
        let p = &e.publicado["111"];
        assert_eq!(p.menor, Some(Some(900)));
        assert_eq!(p.precos["m0"], 900);
        assert_eq!(p.camps, vec!["c1"]);
        assert_eq!(p.lojas.as_deref(), Some(&["m0".to_string()][..]));
        assert_eq!(p.sumido, 1);
        assert_eq!(e.publicado["222"].menor, Some(None));
        assert!(e.publicado["222"].aviso_sumido);
        assert_eq!(e.lojas_ext["m0"], "350");
    }

    #[test]
    fn estado_ausente_ou_ilegivel_vira_vazio_com_aviso() {
        let (e, aviso) = ler_estado(Path::new("/nao/existe/_estado.json"));
        assert_eq!(e, Estado::default());
        assert!(aviso.unwrap().contains("não encontrado"));
        let a = arquivo("{quebrado");
        let (e, aviso) = ler_estado(&a.0);
        assert_eq!(e, Estado::default());
        assert!(aviso.unwrap().contains("ilegível"));
    }

    #[test]
    fn local_le_coordenadas() {
        let a = arquivo(r#"{"latitude": -1.5, "longitude": -40.25, "codigo_ibge": "123"}"#);
        assert_eq!(
            ler_local(&a.0).unwrap(),
            Local {
                latitude: -1.5,
                longitude: -40.25,
                codigo_ibge: "123".into()
            }
        );
        let a = arquivo(r#"{"latitude": "x"}"#);
        assert!(ler_local(&a.0).is_err());
    }
}
