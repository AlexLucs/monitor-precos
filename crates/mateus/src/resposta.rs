//! Leitura das respostas da API e dos arquivos gravados.

use serde_json::Value;

/// Hits de uma resposta de busca (simples ou com "results"), ou None quando falta a
/// lista "hits": resposta de erro e loja sem resposta, nao "sem o produto".
pub fn hits_ou_none(v: &Value) -> Option<Vec<Value>> {
    let o = v.as_object()?;
    if let Some(Value::Array(h)) = o.get("hits") {
        return Some(h.iter().filter(|x| x.is_object()).cloned().collect());
    }
    match o.get("results") {
        Some(Value::Array(r)) if !r.is_empty() => {
            let mut saida = Vec::new();
            for parte in r {
                saida.extend(hits_ou_none(parte)?);
            }
            Some(saida)
        }
        _ => None,
    }
}

/// Hits de forma tolerante (como hits_de do Python).
fn hits_de(v: &Value) -> Vec<Value> {
    let Some(o) = v.as_object() else {
        return vec![];
    };
    if let Some(Value::Array(r)) = o.get("results") {
        return r
            .iter()
            .filter(|x| x.is_object())
            .flat_map(hits_de)
            .collect();
    }
    match o.get("hits") {
        Some(Value::Array(h)) => h.iter().filter(|x| x.is_object()).cloned().collect(),
        _ => vec![],
    }
}

/// Junta hits de qualquer formato conhecido: busca, lote, HAR e o --salvar do Python.
pub fn todos_hits(v: &Value) -> Vec<Value> {
    match v {
        Value::Object(o) => {
            if let Some(Value::Object(log)) = o.get("log") {
                let mut saida = Vec::new();
                if let Some(Value::Array(entradas)) = log.get("entries") {
                    for e in entradas {
                        let texto = e
                            .get("response")
                            .and_then(|r| r.get("content"))
                            .and_then(|c| c.get("text"))
                            .and_then(Value::as_str);
                        if let Some(t) = texto
                            && let Ok(j) = serde_json::from_str::<Value>(t)
                        {
                            saida.extend(todos_hits(&j));
                        }
                    }
                }
                return saida;
            }
            if matches!(o.get("hits"), Some(Value::Array(_)))
                || matches!(o.get("results"), Some(Value::Array(_)))
            {
                return hits_de(v);
            }
            o.values().flat_map(todos_hits).collect()
        }
        Value::Array(l) => l.iter().flat_map(todos_hits).collect(),
        _ => vec![],
    }
}

fn invalido(c: char) -> bool {
    matches!(c, '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}')
}

fn limpar_texto(t: &str) -> String {
    t.chars().filter(|c| !invalido(*c)).collect()
}

/// Tira de todo texto os caracteres de controle que quebrariam estado e telas.
pub fn limpar_json(v: Value) -> Value {
    match v {
        Value::String(s) => Value::String(limpar_texto(&s)),
        Value::Array(l) => Value::Array(l.into_iter().map(limpar_json).collect()),
        Value::Object(o) => Value::Object(
            o.into_iter()
                .map(|(k, x)| (limpar_texto(&k), limpar_json(x)))
                .collect(),
        ),
        outro => outro,
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn sem_hits_e_falha_e_hits_vazio_e_sem_o_produto() {
        assert_eq!(hits_ou_none(&json!({"message": "erro"})), None);
        assert_eq!(hits_ou_none(&json!({"hits": []})), Some(vec![]));
        assert_eq!(
            hits_ou_none(&json!({"hits": [{"a": 1}, 3]})),
            Some(vec![json!({"a": 1})])
        );
        assert_eq!(
            hits_ou_none(&json!({"results": [{"hits": [{"a": 1}]}, {"hits": []}]})),
            Some(vec![json!({"a": 1})])
        );
        assert_eq!(
            hits_ou_none(&json!({"results": [{"hits": []}, {"message": "x"}]})),
            None
        );
        assert_eq!(hits_ou_none(&json!({"results": []})), None);
        assert_eq!(hits_ou_none(&json!([1])), None);
    }

    #[test]
    fn todos_hits_le_lote_har_e_salvar() {
        let lote = json!({"results": [{"hits": [{"b": 1}]}, {"hits": [{"b": 2}]}]});
        assert_eq!(todos_hits(&lote).len(), 2);
        let har = json!({"log": {"entries": [
            {"response": {"content": {"text": "{\"hits\": [{\"b\": 3}]}"}}},
            {"response": {"content": {"text": "nao json"}}}
        ]}});
        assert_eq!(todos_hits(&har), vec![json!({"b": 3})]);
        let salvar = json!({"gerado_em": "x", "respostas": [
            {"pedido": {"requests": []}, "json": {"results": [{"hits": [{"b": 4}]}]}},
            {"pedido": null, "json": null}
        ]});
        assert_eq!(todos_hits(&salvar), vec![json!({"b": 4})]);
    }

    #[test]
    fn caractere_de_controle_sai_dos_textos() {
        let v = limpar_json(json!({"na\u{1}me": ["a\u{0}b\tc\n", {"x": "\u{fffe}ok"}], "n": 1}));
        assert_eq!(v, json!({"name": ["ab\tc\n", {"x": "ok"}], "n": 1}));
    }
}
