//! Valores basicos: numeros da API, centavos, reais, texto e medidas.

use serde_json::Value;

/// Grandeza da unidade base de comparacao.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Unidade {
    L,
    Kg,
    Un,
}

/// Medida ja convertida para a unidade base (1500 ML = 1,5 L).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Medida {
    pub valor: f64,
    pub unidade: Unidade,
}

/// Numero da API: numero JSON ou texto ("9,90"). Booleano, nulo e nao finito nao sao numero.
pub fn num(v: &Value) -> Option<f64> {
    let f = match v {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) => s.trim().replace(',', ".").parse::<f64>().ok()?,
        _ => return None,
    };
    f.is_finite().then_some(f)
}

/// Reais em centavos, com o mesmo arredondamento do `int(round(v * 100))` do Python.
pub fn centavos(reais: f64) -> i64 {
    (reais * 100.0).round_ties_even() as i64
}

/// "1.249,90" a partir de centavos (sem "R$", como o Python).
pub fn reais(c: i64) -> String {
    let abs = c.unsigned_abs();
    let inteiro = (abs / 100).to_string();
    let mut grupos = String::new();
    for (i, ch) in inteiro.chars().enumerate() {
        if i > 0 && (inteiro.len() - i).is_multiple_of(3) {
            grupos.push('.');
        }
        grupos.push(ch);
    }
    format!(
        "{}{},{:02}",
        if c < 0 { "-" } else { "" },
        grupos,
        abs % 100
    )
}

/// Letra sem acento; None para o que nao e ASCII nem letra acentuada conhecida.
/// Equivale ao NFKD + ASCII do Python para o texto em portugues da API.
fn sem_acento(c: char) -> Option<char> {
    if c.is_ascii() {
        return Some(c);
    }
    let base = match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'Á' | 'À' | 'Â' | 'Ã' | 'Ä' | 'Å' => 'A',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'É' | 'È' | 'Ê' | 'Ë' => 'E',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'Í' | 'Ì' | 'Î' | 'Ï' => 'I',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'O',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'Ú' | 'Ù' | 'Û' | 'Ü' => 'U',
        'ç' => 'c',
        'Ç' => 'C',
        'ñ' => 'n',
        'Ñ' => 'N',
        'ý' | 'ÿ' => 'y',
        'Ý' => 'Y',
        _ => return None,
    };
    Some(base)
}

/// Sem acento, minusculas e espacos colapsados.
pub fn normalizar(t: &str) -> String {
    let s: String = t
        .chars()
        .filter_map(sem_acento)
        .collect::<String>()
        .to_lowercase();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Palavras [a-z0-9]+ do texto normalizado ("coca-cola" -> coca, cola).
pub fn palavras(t: &str) -> Vec<String> {
    normalizar(t)
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect()
}

/// Medida na unidade base, pela tabela UNIDADES do Python.
pub fn medida_base(valor: &Value, tipo: &str) -> Option<Medida> {
    let (unidade, fator) = match normalizar(tipo).as_str() {
        "l" => (Unidade::L, 1.0),
        "ml" => (Unidade::L, 0.001),
        "kg" => (Unidade::Kg, 1.0),
        "g" => (Unidade::Kg, 0.001),
        "un" | "unidade" => (Unidade::Un, 1.0),
        _ => return None,
    };
    let v = num(valor)?;
    Some(Medida {
        valor: v * fator,
        unidade,
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn med(v: f64, u: Unidade) -> Option<Medida> {
        Some(Medida {
            valor: v,
            unidade: u,
        })
    }

    #[test]
    fn medida_1500ml_e_1_5_l() {
        assert_eq!(medida_base(&json!(1500), "ML"), med(1.5, Unidade::L));
        assert_eq!(medida_base(&json!("500"), "G"), med(0.5, Unidade::Kg));
        assert_eq!(medida_base(&json!(1), "Unidade"), med(1.0, Unidade::Un));
        assert_eq!(medida_base(&json!(2), "l"), med(2.0, Unidade::L));
        assert_eq!(medida_base(&json!(1), "xx"), None);
        assert_eq!(medida_base(&json!(null), "L"), None);
    }

    #[test]
    fn reais_com_milhar() {
        assert_eq!(reais(0), "0,00");
        assert_eq!(reais(769), "7,69");
        assert_eq!(reais(124_990), "1.249,90");
        assert_eq!(reais(123_456_789), "1.234.567,89");
        assert_eq!(reais(-60), "-0,60");
    }

    #[test]
    fn num_recusa_lixo() {
        assert_eq!(num(&json!(9.9)), Some(9.9));
        assert_eq!(num(&json!("9,90")), Some(9.9));
        assert_eq!(num(&json!("7")), Some(7.0));
        assert_eq!(num(&json!(true)), None);
        assert_eq!(num(&json!(null)), None);
        assert_eq!(num(&json!("nan")), None);
        assert_eq!(num(&json!("inf")), None);
        assert_eq!(num(&json!("abc")), None);
        assert_eq!(num(&json!([1])), None);
    }

    #[test]
    fn centavos_arredonda_como_python() {
        assert_eq!(centavos(2.675), 268);
        assert_eq!(centavos(0.125), 12);
        assert_eq!(centavos(0.135), 14);
        assert_eq!(centavos(9.9), 990);
    }

    #[test]
    fn normalizar_e_palavras() {
        assert_eq!(normalizar("  Açúcar   CRISTAL "), "acucar cristal");
        assert_eq!(
            palavras("Coca-Cola Zero 2L"),
            vec!["coca", "cola", "zero", "2l"]
        );
    }
}
