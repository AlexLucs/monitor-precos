//! Regras das telas sem egui: textos, desconto, variacao, ordem, filtro, serie e CSV.

use dados::{Cartao, PontoSerie};
use nucleo::valores::{Unidade, normalizar, reais};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ordem {
    Desconto,
    Queda,
    Nome,
}

impl Ordem {
    pub const TODAS: [Ordem; 3] = [Ordem::Desconto, Ordem::Queda, Ordem::Nome];
    pub fn texto(self) -> &'static str {
        match self {
            Ordem::Desconto => "maior desconto",
            Ordem::Queda => "maior queda no período",
            Ordem::Nome => "nome",
        }
    }
}

pub fn sigla(u: Unidade) -> &'static str {
    match u {
        Unidade::L => "L",
        Unidade::Kg => "kg",
        Unidade::Un => "un",
    }
}

/// "% OFF" do menor preco em relacao ao "de" (inteiro, arredondado para baixo).
pub fn desconto(c: &Cartao) -> Option<i64> {
    match (c.de, c.menor) {
        (Some(de), Some(m)) if de > m && de > 0 => Some((de - m) * 100 / de),
        _ => None,
    }
}

/// Unidade em que o preco e comparado (kg ou L do granel, ou a da medida).
pub fn unidade(c: &Cartao) -> Option<Unidade> {
    match c.medida {
        Some(m) => Some(m.unidade),
        // granel sem medida cadastrada: o site vende por kg
        None if c.granel => Some(Unidade::Kg),
        None => None,
    }
}

/// Preco por unidade do cartao, em centavos (granel: o proprio menor).
pub fn por_unidade(c: &Cartao, preco: i64) -> Option<i64> {
    if c.granel {
        return Some(preco);
    }
    let m = c.medida.filter(|m| m.valor > 0.0)?;
    Some((preco as f64 / m.valor).round() as i64)
}

/// Texto pequeno ao lado do preco: "/kg" no granel, "5,50/L" com medida.
pub fn texto_unidade(c: &Cartao) -> String {
    let (Some(m), Some(u)) = (c.menor, unidade(c)) else {
        return String::new();
    };
    if c.granel {
        return format!("/{}", sigla(u));
    }
    match por_unidade(c, m) {
        Some(p) if u != Unidade::Un => format!("{}/{}", reais(p), sigla(u)),
        _ => String::new(),
    }
}

/// "Loja A" ou "Loja A +2".
pub fn texto_lojas(c: &Cartao) -> String {
    match c.lojas.as_slice() {
        [] => String::new(),
        [uma] => uma.clone(),
        [primeira, resto @ ..] => format!("{primeira} +{}", resto.len()),
    }
}

/// Variacao do menor preco no periodo da serie (primeiro ponto com preco ate o atual), em %.
pub fn variacao(c: &Cartao) -> Option<f64> {
    let atual = c.menor?;
    let inicio = c.serie.iter().find_map(|p| p.menor)?;
    if inicio <= 0 {
        return None;
    }
    Some((atual - inicio) as f64 * 100.0 / inicio as f64)
}

pub fn filtrar<'a>(cartoes: &'a [Cartao], busca: &str) -> Vec<&'a Cartao> {
    let termos: Vec<String> = normalizar(busca)
        .split_whitespace()
        .map(str::to_string)
        .collect();
    cartoes
        .iter()
        .filter(|c| {
            let alvo = format!("{} {}", normalizar(&c.nome), c.barcode);
            termos.iter().all(|t| alvo.contains(t.as_str()))
        })
        .collect()
}

fn fracao_desconto(c: &Cartao) -> f64 {
    match (c.de, c.menor) {
        (Some(de), Some(m)) if de > m && de > 0 => (de - m) as f64 / de as f64,
        _ => -1.0,
    }
}

pub fn ordenar(cartoes: &mut [&Cartao], ordem: Ordem) {
    // sem preco (sem estoque) sempre no fim
    cartoes.sort_by(|a, b| {
        let fim = a.menor.is_none().cmp(&b.menor.is_none());
        let resto = match ordem {
            // fracao exata (o selo arredonda para baixo; 6,9% e 6,1% nao empatam)
            Ordem::Desconto => fracao_desconto(b).total_cmp(&fracao_desconto(a)),
            // a que mais caiu primeiro; sem historico vai depois das que subiram
            Ordem::Queda => variacao(a)
                .unwrap_or(f64::MAX)
                .total_cmp(&variacao(b).unwrap_or(f64::MAX)),
            Ordem::Nome => normalizar(&a.nome).cmp(&normalizar(&b.nome)),
        };
        fim.then(resto)
            .then_with(|| normalizar(&a.nome).cmp(&normalizar(&b.nome)))
    });
}

/// Instante "AAAA-MM-DDTHH:MM..." em dias desde 1970 (hora local, sem fuso).
pub fn dias(quando: &str) -> Option<f64> {
    let base = quando.get(..16)?;
    let t = chrono::NaiveDateTime::parse_from_str(base, "%Y-%m-%dT%H:%M").ok()?;
    Some(t.and_utc().timestamp() as f64 / 86_400.0)
}

/// "16/12 08:35" para os rotulos.
pub fn data_curta(quando: &str) -> String {
    match (quando.get(5..7), quando.get(8..10), quando.get(11..16)) {
        (Some(m), Some(d), Some(h)) => format!("{d}/{m} {h}"),
        _ => quando.to_string(),
    }
}

/// Inicio do periodo de `n` dias antes de agora, no formato das checagens.
pub fn desde_dias(n: i64) -> String {
    (chrono::Local::now() - chrono::Duration::days(n))
        .format("%Y-%m-%dT%H:%M")
        .to_string()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Dia {
    pub dia: String,
    pub menor: Option<i64>,
    pub maior: Option<i64>,
    pub ultimo: Option<i64>,
    pub checagens: usize,
}

/// Uma linha por dia: menor, maior e ultimo preco, e quantas checagens.
pub fn por_dia(serie: &[PontoSerie]) -> Vec<Dia> {
    let mut saida: Vec<Dia> = Vec::new();
    for p in serie {
        let dia = p.quando.get(..10).unwrap_or(&p.quando).to_string();
        if saida.last().is_none_or(|d| d.dia != dia) {
            saida.push(Dia {
                dia,
                menor: None,
                maior: None,
                ultimo: None,
                checagens: 0,
            });
        }
        if let Some(d) = saida.last_mut() {
            d.checagens += 1;
            d.ultimo = p.menor;
            if let Some(m) = p.menor {
                d.menor = Some(d.menor.map_or(m, |x| x.min(m)));
                d.maior = Some(d.maior.map_or(m, |x| x.max(m)));
            }
        }
    }
    saida
}

/// CSV para planilha brasileira: ";" e virgula decimal.
pub fn csv(nome: &str, serie: &[PontoSerie]) -> String {
    let campo = |s: &str| {
        if s.contains([';', '"', '\n']) {
            format!("\"{}\"", s.replace('"', "\"\""))
        } else {
            s.to_string()
        }
    };
    let valor = |c: Option<i64>| c.map(|c| reais(c).replace('.', "")).unwrap_or_default();
    let mut o = String::from("produto;quando;menor;de;sem estoque\n");
    for p in serie {
        o.push_str(&format!(
            "{};{};{};{};{}\n",
            campo(nome),
            campo(&p.quando),
            valor(p.menor),
            valor(p.de),
            if p.menor.is_none() { "sim" } else { "" }
        ));
    }
    o
}

#[cfg(test)]
pub(crate) mod testes {
    use super::*;
    use nucleo::valores::Medida;

    pub fn ponto(quando: &str, menor: Option<i64>) -> PontoSerie {
        PontoSerie {
            quando: quando.into(),
            menor,
            de: None,
            marcas: 0,
        }
    }

    pub fn cartao(nome: &str, menor: Option<i64>, de: Option<i64>) -> Cartao {
        Cartao {
            barcode: format!("bc-{nome}"),
            nome: nome.into(),
            medida: Some(Medida {
                valor: 2.0,
                unidade: Unidade::L,
            }),
            alvo: None,
            foto: None,
            quando: Some("2026-12-16T08:00:00-03:00".into()),
            menor,
            de,
            granel: false,
            lojas: vec!["Hiper".into(), "Mix".into(), "Express".into()],
            campanhas: vec![],
            avisado: menor,
            serie: vec![],
        }
    }

    #[test]
    fn desconto_e_textos() {
        let c = cartao("Coca", Some(1099), Some(1179));
        assert_eq!(desconto(&c), Some(6));
        assert_eq!(desconto(&cartao("x", Some(1099), Some(1099))), None);
        assert_eq!(desconto(&cartao("x", None, Some(1099))), None);
        assert_eq!(texto_unidade(&c), "5,50/L");
        assert_eq!(texto_lojas(&c), "Hiper +2");
        let mut g = cartao("Salmão", Some(10989), None);
        g.granel = true;
        g.medida = Some(Medida {
            valor: 1.0,
            unidade: Unidade::Kg,
        });
        assert_eq!(texto_unidade(&g), "/kg");
        assert_eq!(por_unidade(&g, 10989), Some(10989));
        g.medida = None;
        assert_eq!(texto_unidade(&g), "/kg");
    }

    #[test]
    fn variacao_no_periodo() {
        let mut c = cartao("Zero", Some(859), None);
        assert_eq!(variacao(&c), None);
        c.serie = vec![
            ponto("2026-12-01T08:00", None),
            ponto("2026-12-02T08:00", Some(579)),
        ];
        let v = variacao(&c).unwrap();
        assert!((v - 48.36).abs() < 0.01, "{v}");
    }

    #[test]
    fn filtro_sem_acento_e_por_codigo() {
        let mut cs = vec![
            cartao("Filé De Salmão", Some(1), None),
            cartao("Coca Zero", Some(1), None),
        ];
        cs[1].barcode = "7894900701517".into();
        assert_eq!(filtrar(&cs, "salmao file").len(), 1);
        assert_eq!(filtrar(&cs, "78949007").len(), 1);
        assert_eq!(filtrar(&cs, "").len(), 2);
    }

    #[test]
    fn ordem_com_sem_estoque_no_fim() {
        let cs = [
            cartao("B", Some(500), Some(1000)),
            cartao("A", None, None),
            cartao("C", Some(300), Some(330)),
        ];
        let mut v: Vec<&Cartao> = cs.iter().collect();
        ordenar(&mut v, Ordem::Desconto);
        assert_eq!(v.iter().map(|c| c.nome.as_str()).collect::<String>(), "BCA");
        ordenar(&mut v, Ordem::Nome);
        assert_eq!(v.iter().map(|c| c.nome.as_str()).collect::<String>(), "BCA");
    }

    #[test]
    fn desconto_exato_e_queda() {
        // 6,9% e 6,1%: o selo mostra 6% nos dois, mas a ordem respeita a fracao
        let cs = [
            cartao("Pouco", Some(939), Some(1000)),
            cartao("Muito", Some(931), Some(1000)),
        ];
        let mut v: Vec<&Cartao> = cs.iter().collect();
        ordenar(&mut v, Ordem::Desconto);
        assert_eq!(v[0].nome, "Muito");
        let mut caiu = cartao("Caiu", Some(800), None);
        caiu.serie = vec![ponto("2026-12-01T08:00", Some(1000))];
        let mut subiu = cartao("Subiu", Some(1100), None);
        subiu.serie = vec![ponto("2026-12-01T08:00", Some(1000))];
        let novo = cartao("Novo", Some(500), None);
        let cs = [subiu, novo, caiu];
        let mut v: Vec<&Cartao> = cs.iter().collect();
        ordenar(&mut v, Ordem::Queda);
        assert_eq!(
            v.iter().map(|c| c.nome.as_str()).collect::<Vec<_>>(),
            ["Caiu", "Subiu", "Novo"]
        );
    }

    #[test]
    fn datas() {
        assert_eq!(dias("1970-01-02T12:00"), Some(1.5));
        assert_eq!(dias("2026-12-16T08:00:03-03:00"), dias("2026-12-16T08:00"));
        assert_eq!(dias("lixo"), None);
        assert_eq!(data_curta("2026-12-16T08:35:00-03:00"), "16/12 08:35");
    }

    #[test]
    fn dias_e_csv() {
        let s = vec![
            ponto("2026-12-15T08:00", Some(900)),
            ponto("2026-12-15T14:00", None),
            ponto("2026-12-15T20:00", Some(950)),
            ponto("2026-12-16T08:00", Some(124_990)),
        ];
        let d = por_dia(&s);
        assert_eq!(d.len(), 2);
        assert_eq!(
            (d[0].menor, d[0].maior, d[0].ultimo, d[0].checagens),
            (Some(900), Some(950), Some(950), 3)
        );
        let t = csv("Leite; 1L", &s);
        assert!(t.starts_with("produto;quando;menor;de;sem estoque\n"));
        assert!(t.contains("\"Leite; 1L\";2026-12-15T08:00;9,00;;\n"), "{t}");
        assert!(t.contains(";2026-12-15T14:00;;;sim\n"), "{t}");
        assert!(t.contains(";1249,90;"), "{t}");
    }
}
