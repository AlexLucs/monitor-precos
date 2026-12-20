//! Leitura e texto dos campos de gerenciar: preco, medida, intervalo e nome sugerido.

use nucleo::valores::{Medida, Unidade};

/// Limite de tamanho dos campos de texto (caracteres).
pub const LIMITE_CAMPO: usize = 200;
pub const LIMITE_CEP: usize = 9;

/// Texto colado da area de transferencia, seguro para um campo de uma linha:
/// quebras e tabulacoes viram espaco, caracteres de controle e invisiveis
/// (largura zero, direcao do texto, BOM) saem, espacos repetidos viram um so e o
/// tamanho fica limitado a `LIMITE_CAMPO`.
pub fn limpar_colado(t: &str) -> String {
    let invisivel = |c: char| {
        matches!(c,
            '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}' | '\u{FEFF}' | '\u{00AD}')
    };
    let mut s = String::new();
    let mut espaco = false;
    for c in t.chars() {
        let c = if c.is_whitespace() { ' ' } else { c };
        if c.is_control() || invisivel(c) {
            continue;
        }
        if c == ' ' {
            if espaco || s.is_empty() {
                continue;
            }
            espaco = true;
        } else {
            espaco = false;
        }
        s.push(c);
        if s.chars().count() >= LIMITE_CAMPO {
            break;
        }
    }
    s.trim_end().to_string()
}

/// Intervalo geral padrao (minutos) e limites aceitos.
pub const INTERVALO_PADRAO: i64 = 60;
pub const INTERVALO_MIN: i64 = 5;
pub const INTERVALO_MAX: i64 = 30 * 24 * 60;
/// Tempo minimo padrao entre avisos do Windows (minutos).
pub const AVISO_PADRAO: i64 = 15;

/// Preco em reais digitado pelo usuario: "3,50", "3.50", "1.249,90", "1,249.90", "R$ 7".
/// Vazio = sem alvo (Ok(None)).
pub fn ler_preco(t: &str) -> Result<Option<i64>, String> {
    let s: String = t
        .trim()
        .trim_start_matches("R$")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if s.is_empty() {
        return Ok(None);
    }
    let invalido = || format!("preço inválido: {}", t.trim());
    if !s
        .chars()
        .all(|c| c.is_ascii_digit() || c == '.' || c == ',')
    {
        return Err(invalido());
    }
    let decimal = match (s.rfind(','), s.rfind('.')) {
        (Some(v), Some(p)) => Some(v.max(p)),
        (Some(v), None) => (s.matches(',').count() == 1).then_some(v),
        (None, Some(p)) => (s.matches('.').count() == 1 && s.len() - p - 1 <= 2).then_some(p),
        (None, None) => None,
    };
    let (inteira, frac) = match decimal {
        Some(i) => (&s[..i], &s[i + 1..]),
        None => (s.as_str(), ""),
    };
    let inteira: String = inteira.chars().filter(char::is_ascii_digit).collect();
    if frac.len() > 2 || !frac.chars().all(|c| c.is_ascii_digit()) || inteira.len() > 9 {
        return Err(invalido());
    }
    let reais: i64 = if inteira.is_empty() {
        0
    } else {
        inteira.parse().map_err(|_| invalido())?
    };
    let cent: i64 = match frac.len() {
        0 => 0,
        1 => frac.parse::<i64>().map_err(|_| invalido())? * 10,
        _ => frac.parse().map_err(|_| invalido())?,
    };
    let v = reais * 100 + cent;
    if v <= 0 {
        return Err(invalido());
    }
    Ok(Some(v))
}

/// "3,50" a partir de centavos.
pub fn texto_preco(c: i64) -> String {
    format!("{},{:02}", c / 100, c % 100)
}

fn numero(t: &str) -> Option<f64> {
    let v: f64 = t.trim().replace(',', ".").parse().ok()?;
    (v.is_finite() && v > 0.0).then_some(v)
}

/// Medida digitada: "1,5 L", "500 ml", "500g", "1 kg", "12 un". Vazio = sem medida.
pub fn ler_medida(t: &str) -> Result<Option<Medida>, String> {
    let s = t.trim().to_lowercase();
    if s.is_empty() {
        return Ok(None);
    }
    let corte = s
        .find(|c: char| c.is_alphabetic())
        .ok_or_else(|| format!("medida sem unidade: {}", t.trim()))?;
    let (n, u) = s.split_at(corte);
    let v = numero(n).ok_or_else(|| format!("medida inválida: {}", t.trim()))?;
    let (valor, unidade) = match u.trim() {
        "l" | "lt" | "litro" | "litros" => (v, Unidade::L),
        "ml" => (v / 1000.0, Unidade::L),
        "kg" | "quilo" | "quilos" => (v, Unidade::Kg),
        "g" | "gr" | "gramas" => (v / 1000.0, Unidade::Kg),
        "un" | "und" | "unid" | "unidade" | "unidades" => (v, Unidade::Un),
        _ => return Err(format!("unidade desconhecida: {}", u.trim())),
    };
    Ok(Some(Medida { valor, unidade }))
}

fn decimal(v: f64) -> String {
    let t = format!("{:.3}", v);
    let t = t.trim_end_matches('0').trim_end_matches('.');
    t.replace('.', ",")
}

/// Texto da medida na unidade mais natural: 0,5 L -> "500 ml", 1,5 L -> "1,5 L".
pub fn texto_medida(m: &Medida) -> String {
    match m.unidade {
        Unidade::L if m.valor < 1.0 => format!("{} ml", decimal(m.valor * 1000.0)),
        Unidade::L => format!("{} L", decimal(m.valor)),
        Unidade::Kg if m.valor < 1.0 => format!("{} g", decimal(m.valor * 1000.0)),
        Unidade::Kg => format!("{} kg", decimal(m.valor)),
        Unidade::Un => format!("{} un", decimal(m.valor)),
    }
}

/// Intervalo digitado: "30 min", "2 h", "1 d", "45" (minutos). Entre 5 min e 30 dias.
pub fn ler_intervalo(t: &str) -> Result<i64, String> {
    let s = t.trim().to_lowercase();
    let corte = s.find(|c: char| c.is_alphabetic()).unwrap_or(s.len());
    let (n, u) = s.split_at(corte);
    let v = numero(n).ok_or_else(|| format!("intervalo inválido: {}", t.trim()))?;
    let fator = match u.trim() {
        "" | "m" | "min" | "mins" | "minuto" | "minutos" => 1.0,
        "h" | "hr" | "hora" | "horas" => 60.0,
        "d" | "dia" | "dias" => 1440.0,
        _ => return Err(format!("unidade de tempo desconhecida: {}", u.trim())),
    };
    let min = (v * fator).round() as i64;
    if !(INTERVALO_MIN..=INTERVALO_MAX).contains(&min) {
        return Err("o intervalo vai de 5 min a 30 dias".into());
    }
    Ok(min)
}

/// Unidade escolhida no campo de tempo (numero + unidade, sem formato para adivinhar).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnidadeTempo {
    Min,
    H,
    D,
}

impl UnidadeTempo {
    pub const TODAS: [UnidadeTempo; 3] = [UnidadeTempo::Min, UnidadeTempo::H, UnidadeTempo::D];
    pub fn texto(self) -> &'static str {
        match self {
            UnidadeTempo::Min => "minutos",
            UnidadeTempo::H => "horas",
            UnidadeTempo::D => "dias",
        }
    }
    pub fn fator(self) -> i64 {
        match self {
            UnidadeTempo::Min => 1,
            UnidadeTempo::H => 60,
            UnidadeTempo::D => 1440,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tempo {
    pub valor: i64,
    pub unidade: UnidadeTempo,
}

impl Default for Tempo {
    fn default() -> Tempo {
        Tempo::de_min(INTERVALO_PADRAO)
    }
}

impl Tempo {
    /// Na maior unidade que divide exato: 180 -> 3 horas, 2880 -> 2 dias, 90 -> 90 minutos.
    pub fn de_min(m: i64) -> Tempo {
        let unidade = if m > 0 && m % 1440 == 0 {
            UnidadeTempo::D
        } else if m > 0 && m % 60 == 0 {
            UnidadeTempo::H
        } else {
            UnidadeTempo::Min
        };
        Tempo {
            valor: m / unidade.fator(),
            unidade,
        }
    }
    pub fn minutos(self) -> i64 {
        self.valor * self.unidade.fator()
    }
}

/// Confere o intervalo (5 min a 30 dias).
pub fn validar_intervalo(min: i64) -> Result<i64, String> {
    if (INTERVALO_MIN..=INTERVALO_MAX).contains(&min) {
        Ok(min)
    } else {
        Err("o intervalo vai de 5 minutos a 30 dias".into())
    }
}

/// 90 -> "1 h 30 min", 1440 -> "1 d".
pub fn texto_intervalo(min: i64) -> String {
    let (d, h, m) = (min / 1440, min % 1440 / 60, min % 60);
    let mut partes = Vec::new();
    if d > 0 {
        partes.push(format!("{d} d"));
    }
    if h > 0 {
        partes.push(format!("{h} h"));
    }
    if m > 0 || partes.is_empty() {
        partes.push(format!("{m} min"));
    }
    partes.join(" ")
}

/// Nome sugerido: sem emoji nem simbolos e sem " - " (porta do nome_limpo do Python).
pub fn nome_limpo(t: &str) -> String {
    let t: String = t
        .chars()
        .filter(|&c| c.is_alphanumeric() || c.is_whitespace() || ".,-/%()&'+:ºª°".contains(c))
        .collect();
    t.replace(" - ", " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn colar_limpa_o_texto() {
        assert_eq!(limpar_colado("  coca\r\nzero\t2l  "), "coca zero 2l");
        assert_eq!(
            limpar_colado("789\u{200B}490\u{202E}0701517\u{0}"),
            "7894900701517"
        );
        assert_eq!(limpar_colado("\u{FEFF}café"), "café");
        assert_eq!(
            limpar_colado(&"a".repeat(500)).chars().count(),
            LIMITE_CAMPO
        );
        assert_eq!(limpar_colado("\n\n"), "");
    }

    #[test]
    fn precos_nos_formatos_brasileiro_e_americano() {
        assert_eq!(ler_preco("3,50"), Ok(Some(350)));
        assert_eq!(ler_preco("3.50"), Ok(Some(350)));
        assert_eq!(ler_preco("1.249,90"), Ok(Some(124990)));
        assert_eq!(ler_preco("1,249.90"), Ok(Some(124990)));
        assert_eq!(ler_preco("1.249"), Ok(Some(124900)));
        assert_eq!(ler_preco("R$ 7"), Ok(Some(700)));
        assert_eq!(ler_preco("0,5"), Ok(Some(50)));
        assert_eq!(ler_preco("  "), Ok(None));
        assert!(ler_preco("abc").is_err());
        assert!(ler_preco("0").is_err());
        assert!(ler_preco("3,505").is_err());
        assert_eq!(texto_preco(124990), "1249,90");
    }

    #[test]
    fn medidas() {
        let m = ler_medida("500 ml").expect("ok").expect("medida");
        assert_eq!((m.valor, m.unidade), (0.5, Unidade::L));
        assert_eq!(texto_medida(&m), "500 ml");
        let m = ler_medida("1,5L").expect("ok").expect("medida");
        assert_eq!(texto_medida(&m), "1,5 L");
        assert_eq!(
            texto_medida(&ler_medida("400g").expect("ok").expect("m")),
            "400 g"
        );
        assert_eq!(ler_medida(""), Ok(None));
        assert!(ler_medida("12").is_err());
        assert!(ler_medida("3 xícaras").is_err());
    }

    #[test]
    fn intervalos() {
        assert_eq!(ler_intervalo("30 min"), Ok(30));
        assert_eq!(ler_intervalo("2 h"), Ok(120));
        assert_eq!(ler_intervalo("1,5h"), Ok(90));
        assert_eq!(ler_intervalo("1 d"), Ok(1440));
        assert_eq!(ler_intervalo("45"), Ok(45));
        assert!(ler_intervalo("2 min").is_err());
        assert!(ler_intervalo("31 d").is_err());
        assert_eq!(texto_intervalo(90), "1 h 30 min");
        assert_eq!(texto_intervalo(1440), "1 d");
        assert_eq!(texto_intervalo(5), "5 min");
    }

    #[test]
    fn tempo_numero_e_unidade() {
        assert_eq!(
            Tempo::de_min(180),
            Tempo {
                valor: 3,
                unidade: UnidadeTempo::H
            }
        );
        assert_eq!(
            Tempo::de_min(2880),
            Tempo {
                valor: 2,
                unidade: UnidadeTempo::D
            }
        );
        assert_eq!(Tempo::de_min(90).minutos(), 90);
        assert_eq!(Tempo::de_min(90).unidade, UnidadeTempo::Min);
        assert!(validar_intervalo(4).is_err());
        assert!(validar_intervalo(31 * 1440).is_err());
        assert_eq!(validar_intervalo(30 * 1440), Ok(43200));
    }

    #[test]
    fn nome_sugerido() {
        assert_eq!(nome_limpo("Mateus Mais Express⚡️"), "Mateus Mais Express");
        assert_eq!(
            nome_limpo("Refrigerante Coca-Cola - 2L 🥤"),
            "Refrigerante Coca-Cola 2L"
        );
    }
}
