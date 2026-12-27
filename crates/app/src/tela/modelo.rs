//! Regras das telas sem egui: textos, desconto, variacao, ordem, filtro e serie.

use dados::{Cartao, PontoSerie};
use nucleo::valores::{Escala, Unidade, normalizar, reais};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ordem {
    Desconto,
    Recente,
    Nome,
}

impl Ordem {
    pub const TODAS: [Ordem; 3] = [Ordem::Desconto, Ordem::Recente, Ordem::Nome];
    pub fn texto(self) -> &'static str {
        match self {
            Ordem::Desconto => "maior desconto",
            Ordem::Recente => "modificação mais recente",
            Ordem::Nome => "nome",
        }
    }
}

/// Filtro da vitrine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filtro {
    Todos,
    AbaixoDaMedia,
    MenorPreco,
    Promocao,
    SemEstoque,
}

impl Filtro {
    pub const TODOS: [Filtro; 5] = [
        Filtro::Todos,
        Filtro::AbaixoDaMedia,
        Filtro::MenorPreco,
        Filtro::Promocao,
        Filtro::SemEstoque,
    ];
    pub fn texto(self) -> &'static str {
        match self {
            Filtro::Todos => "Todos",
            Filtro::AbaixoDaMedia => "Abaixo da média",
            Filtro::MenorPreco => "Menor em 30 dias",
            Filtro::Promocao => "Em promoção",
            Filtro::SemEstoque => "Sem estoque",
        }
    }
    pub fn aceita(self, c: &Cartao) -> bool {
        match self {
            Filtro::Todos => true,
            Filtro::AbaixoDaMedia => desconto(c).is_some(),
            Filtro::MenorPreco => menor_do_periodo(c),
            Filtro::Promocao => !c.campanhas.is_empty(),
            // produto que ainda nao foi checado nao e "sem estoque"
            Filtro::SemEstoque => c.menor.is_none() && c.quando.is_some(),
        }
    }
}

/// O preco de agora e o menor da serie (30 dias na vitrine) e ela ja teve preco maior.
pub fn menor_do_periodo(c: &Cartao) -> bool {
    c.menor.is_some_and(|m| {
        let mut maior = false;
        for v in c.serie.iter().filter_map(|p| p.menor) {
            if v < m {
                return false;
            }
            maior |= v > m;
        }
        maior
    })
}

/// Media simples entre o maior e o menor preco da serie do cartao (30 dias na
/// vitrine), contando o preco atual.
pub fn media(c: &Cartao) -> Option<f64> {
    let precos = c.serie.iter().filter_map(|p| p.menor).chain(c.menor);
    let (mut lo, mut hi) = (i64::MAX, i64::MIN);
    for p in precos {
        lo = lo.min(p);
        hi = hi.max(p);
    }
    (lo <= hi && lo > 0).then(|| (lo + hi) as f64 / 2.0)
}

/// Quanto o preco atual esta abaixo da media (fracao; negativa = acima).
/// Sem preco: -inf (vai para o fim na ordem por desconto).
pub fn fracao_desconto(c: &Cartao) -> f64 {
    match (c.menor, media(c)) {
        (Some(m), Some(md)) => (md - m as f64) / md,
        _ => f64::NEG_INFINITY,
    }
}

/// Selo "% abaixo da media" (inteiro, arredondado para baixo); None se nao estiver abaixo.
pub fn desconto(c: &Cartao) -> Option<i64> {
    let f = fracao_desconto(c);
    let pct = (f * 100.0 + 1e-9).floor() as i64;
    (f.is_finite() && pct >= 1).then_some(pct)
}

/// Quanto o preco atual esta acima da media de 30 dias (% inteiro, >= 1); None se nao estiver.
pub fn acima_da_media(c: &Cartao) -> Option<i64> {
    let f = fracao_desconto(c);
    let pct = (-f * 100.0 + 1e-9).floor() as i64;
    (f.is_finite() && pct >= 1).then_some(pct)
}

/// Quando o menor preco mudou pela ultima vez na serie (sem estoque nao conta).
pub fn ultima_mudanca(c: &Cartao) -> Option<String> {
    let mut ant: Option<i64> = None;
    let mut quando = None;
    for p in &c.serie {
        if let Some(v) = p.menor {
            if ant.is_some_and(|a| a != v) {
                quando = Some(p.quando.get(..16).unwrap_or(&p.quando).to_string());
            }
            ant = Some(v);
        }
    }
    quando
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

/// Escala do preco por medida do cartao: 100 ml / 100 g na embalagem pequena. No granel o
/// preco ja vem por kg/L e continua assim.
pub fn escala(c: &Cartao) -> Option<Escala> {
    match c.medida {
        Some(m) if !c.granel => Some(Escala::da_medida(m)),
        _ => unidade(c).map(Escala::base),
    }
}

/// Preco na escala pedida, em centavos (granel: o preco ja e por kg/L).
pub fn por_escala(c: &Cartao, preco: i64, e: Escala) -> Option<i64> {
    if c.granel {
        return Some(e.da_base(preco));
    }
    e.da_embalagem(preco, c.medida?.valor)
}

/// Texto pequeno ao lado do preco: "/kg" no granel, "5,50/L" ou "8,59/100 ml" com medida.
pub fn texto_unidade(c: &Cartao) -> String {
    let (Some(m), Some(e)) = (c.menor, escala(c)) else {
        return String::new();
    };
    if c.granel {
        return format!("/{}", e.sigla());
    }
    match por_escala(c, m, e) {
        Some(p) if unidade(c) != Some(Unidade::Un) => format!("{}/{}", reais(p), e.sigla()),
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

pub fn ordenar(cartoes: &mut [&Cartao], ordem: Ordem) {
    // sem preco (sem estoque) sempre no fim
    cartoes.sort_by(|a, b| {
        let fim = a.menor.is_none().cmp(&b.menor.is_none());
        let resto = match ordem {
            // fracao exata (o selo arredonda para baixo; 6,9% e 6,1% nao empatam)
            Ordem::Desconto => fracao_desconto(b).total_cmp(&fracao_desconto(a)),
            // mudanca mais recente primeiro; sem mudanca no periodo vai para o fim
            Ordem::Recente => match (ultima_mudanca(a), ultima_mudanca(b)) {
                (Some(x), Some(y)) => y.cmp(&x),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            },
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

/// Tira da serie os pontos em outra base de comparacao (preco da embalagem x preco por
/// kg/L): lado a lado pareceriam uma mudanca de preco. Vale a base do ultimo ponto com
/// base conhecida; pontos antigos, sem base gravada, ficam. Devolve quantos sairam.
pub fn so_mesma_base(serie: &mut Vec<PontoSerie>) -> usize {
    let Some(atual) = serie.iter().rev().find_map(|p| p.base) else {
        return 0;
    };
    let antes = serie.len();
    serie.retain(|p| p.base.is_none_or(|b| b == atual));
    antes - serie.len()
}

#[cfg(test)]
pub(crate) mod testes {
    use super::*;
    use nucleo::valores::Medida;

    pub fn ponto(quando: &str, menor: Option<i64>) -> PontoSerie {
        PontoSerie {
            checagem: 0,
            quando: quando.into(),
            menor,
            de: None,
            marcas: 0,
            base: None,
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
            serie: vec![],
        }
    }

    /// Cartao com historico de precos (um ponto por dia).
    fn com_serie(nome: &str, atual: i64, precos: &[i64]) -> Cartao {
        let mut c = cartao(nome, Some(atual), None);
        c.serie = precos
            .iter()
            .enumerate()
            .map(|(i, p)| ponto(&format!("2026-12-{:02}T08:00", i + 1), Some(*p)))
            .collect();
        c
    }

    #[test]
    fn filtros_da_vitrine() {
        let barato = com_serie("a", 1000, &[1200, 1100, 1000]);
        assert!(menor_do_periodo(&barato));
        assert!(Filtro::MenorPreco.aceita(&barato) && Filtro::AbaixoDaMedia.aceita(&barato));
        // ja esteve mais barato, ou nunca mudou: sem etiqueta
        assert!(!menor_do_periodo(&com_serie(
            "b",
            1100,
            &[1200, 1000, 1100]
        )));
        assert!(!menor_do_periodo(&com_serie("c", 500, &[500, 500])));
        let mut sem = cartao("d", None, None);
        assert!(Filtro::SemEstoque.aceita(&sem) && !menor_do_periodo(&sem));
        // ainda nao checado e diferente de sem estoque
        sem.quando = None;
        assert!(!Filtro::SemEstoque.aceita(&sem) && Filtro::Todos.aceita(&sem));
        let mut promo = cartao("e", Some(100), None);
        assert!(!Filtro::Promocao.aceita(&promo));
        promo.campanhas.push("Leve 3".into());
        assert!(Filtro::Promocao.aceita(&promo));
    }

    #[test]
    fn desconto_pela_media_de_maximo_e_minimo() {
        // max 1200, min 1000: media 1100; atual 1000 = 9,09% abaixo
        let c = com_serie("Coca", 1000, &[1200, 1100, 1000]);
        assert_eq!(desconto(&c), Some(9));
        assert!((fracao_desconto(&c) - 100.0 / 1100.0).abs() < 1e-9);
        // acima da media: sem selo, fracao negativa
        let c = com_serie("x", 1200, &[1200, 1000]);
        assert_eq!(desconto(&c), None);
        // 1200 contra media 1100 = 9,09% acima
        assert_eq!(acima_da_media(&c), Some(9));
        assert_eq!(acima_da_media(&com_serie("y", 1000, &[1200, 1000])), None);
        assert!(fracao_desconto(&c) < 0.0);
        // preco nunca mudou: 0%, sem selo
        assert_eq!(desconto(&com_serie("x", 500, &[500, 500])), None);
        // sem historico nem estoque: sem selo; o "de" do site nao conta mais
        assert_eq!(desconto(&cartao("x", Some(1099), Some(1179))), None);
        assert_eq!(desconto(&cartao("x", None, Some(1099))), None);
        // o preco atual tambem entra no maximo/minimo
        let c = com_serie("x", 800, &[1000, 1000]);
        assert_eq!(desconto(&c), Some(11)); // media 900
    }

    #[test]
    fn textos() {
        let c = cartao("Coca", Some(1099), Some(1179));
        assert_eq!(texto_unidade(&c), "5,50/L");
        assert_eq!(texto_lojas(&c), "Hiper +2");
        let mut g = cartao("Salmão", Some(10989), None);
        g.granel = true;
        g.medida = Some(Medida {
            valor: 1.0,
            unidade: Unidade::Kg,
        });
        assert_eq!(texto_unidade(&g), "/kg");
        let kg = Escala::base(Unidade::Kg);
        assert_eq!(por_escala(&g, 10989, kg), Some(10989));
        // porcao pequena a granel continua por kg
        g.medida = Some(Medida {
            valor: 0.3,
            unidade: Unidade::Kg,
        });
        assert_eq!(texto_unidade(&g), "/kg");
        g.medida = None;
        assert_eq!(texto_unidade(&g), "/kg");
        let mut z = cartao("Zero-Cal", Some(1489), None);
        z.medida = Some(Medida {
            valor: 0.2,
            unidade: Unidade::L,
        });
        assert_eq!(texto_unidade(&z), "7,45/100 ml");
        // ao lado de um produto grande, volta para o litro
        let comum = Escala::comum([&z, &c].into_iter().filter_map(escala)).expect("escala");
        assert_eq!(comum.sigla(), "L");
        assert_eq!(por_escala(&z, 1489, comum), Some(7445));
    }

    #[test]
    fn ultima_mudanca_de_preco() {
        let mut c = com_serie("x", 900, &[1000, 1000, 900, 900]);
        assert_eq!(ultima_mudanca(&c).as_deref(), Some("2026-12-03T08:00"));
        // sem estoque no meio nao e mudanca; a volta com o mesmo preco tambem nao
        c.serie[1].menor = None;
        assert_eq!(ultima_mudanca(&c).as_deref(), Some("2026-12-03T08:00"));
        assert_eq!(ultima_mudanca(&com_serie("x", 5, &[5, 5])), None);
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
            com_serie("B", 900, &[1000]),
            cartao("A", None, None),
            com_serie("C", 990, &[1000]),
        ];
        let mut v: Vec<&Cartao> = cs.iter().collect();
        ordenar(&mut v, Ordem::Desconto);
        assert_eq!(v.iter().map(|c| c.nome.as_str()).collect::<String>(), "BCA");
        ordenar(&mut v, Ordem::Nome);
        assert_eq!(v.iter().map(|c| c.nome.as_str()).collect::<String>(), "BCA");
    }

    #[test]
    fn desconto_exato_e_mudanca_recente() {
        // 6,9% e 6,1% abaixo da media: o selo mostra 6% nos dois, a ordem respeita a fracao
        let cs = [
            com_serie("Pouco", 939, &[1061]), // media 1000
            com_serie("Muito", 931, &[1069]),
            com_serie("Acima", 1100, &[1000]),
        ];
        let mut v: Vec<&Cartao> = cs.iter().collect();
        ordenar(&mut v, Ordem::Desconto);
        assert_eq!(
            v.iter().map(|c| c.nome.as_str()).collect::<Vec<_>>(),
            ["Muito", "Pouco", "Acima"]
        );
        let cs = [
            com_serie("Antiga", 900, &[1000, 900, 900, 900]),
            com_serie("Parada", 900, &[900, 900]),
            com_serie("Nova", 900, &[1000, 1000, 1000, 900]),
        ];
        let mut v: Vec<&Cartao> = cs.iter().collect();
        ordenar(&mut v, Ordem::Recente);
        assert_eq!(
            v.iter().map(|c| c.nome.as_str()).collect::<Vec<_>>(),
            ["Nova", "Antiga", "Parada"]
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
    fn resumo_por_dia() {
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
    }

    #[test]
    fn serie_nao_mistura_unidades() {
        use nucleo::decisao::Base;
        let com = |q: &str, v, b| PontoSerie {
            base: b,
            ..ponto(q, Some(v))
        };
        let mut s = vec![
            ponto("2026-12-01T08:00", Some(500)),
            com("2026-12-02T08:00", 1000, Some(Base::Por(Unidade::Kg))),
            com("2026-12-03T08:00", 510, Some(Base::Embalagem)),
            ponto("2026-12-04T08:00", None),
        ];
        assert_eq!(so_mesma_base(&mut s), 1);
        assert_eq!(
            s.iter().map(|p| p.menor).collect::<Vec<_>>(),
            [Some(500), Some(510), None]
        );
        assert_eq!(so_mesma_base(&mut s), 0);
    }
}
