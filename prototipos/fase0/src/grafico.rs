//! Dados sinteticos para o grafico e formatacao de datas e precos.
//! Sem rede, disco nem tela: tudo aqui e testavel no Linux.

/// Um ponto do historico: momento (segundos desde 1970, UTC) e preco em centavos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ponto {
    pub segundos: i64,
    pub centavos: i64,
}

/// Gerador pseudoaleatorio simples (xorshift), para os dados serem sempre iguais.
struct Sorteio(u64);

impl Sorteio {
    fn proximo(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// Inteiro em [0, n).
    fn ate(&mut self, n: u64) -> u64 {
        if n == 0 { 0 } else { self.proximo() % n }
    }
}

/// Gera `quantidade` checagens, uma a cada 8 h a partir de `inicio`,
/// com o preco mudando de vez em quando (degraus), sempre entre min e max.
pub fn gerar_historico(quantidade: usize, inicio: i64, semente: u64) -> Vec<Ponto> {
    const MIN: i64 = 599;
    const MAX: i64 = 1299;
    let mut sorteio = Sorteio(semente.max(1));
    let mut centavos: i64 = 899;
    let mut pontos = Vec::with_capacity(quantidade);
    for i in 0..quantidade {
        // ~1 em cada 6 checagens muda o preco
        if sorteio.ate(6) == 0 {
            let passo = (sorteio.ate(9) as i64 - 4) * 10; // -40 a +40 centavos
            centavos = (centavos + passo).clamp(MIN, MAX);
        }
        let segundos = inicio + (i as i64) * 8 * 3600;
        pontos.push(Ponto { segundos, centavos });
    }
    pontos
}

/// Converte uma lista de pontos em degraus: o preco vale ate a checagem seguinte.
/// Retorna pares (x em dias desde 1970, y em reais) so para desenhar.
pub fn degraus(pontos: &[Ponto]) -> Vec<[f64; 2]> {
    let mut saida = Vec::with_capacity(pontos.len() * 2);
    for (i, p) in pontos.iter().enumerate() {
        let x = dias(p.segundos);
        let y = p.centavos as f64 / 100.0;
        if i > 0 {
            // ponto horizontal ate aqui, com o preco anterior
            let anterior = pontos[i - 1].centavos as f64 / 100.0;
            saida.push([x, anterior]);
        }
        saida.push([x, y]);
    }
    saida
}

pub fn dias(segundos: i64) -> f64 {
    segundos as f64 / 86_400.0
}

/// Menor e maior preco (em centavos), com o primeiro momento em que apareceram.
pub fn extremos(pontos: &[Ponto]) -> Option<(Ponto, Ponto)> {
    let primeiro = *pontos.first()?;
    let mut menor = primeiro;
    let mut maior = primeiro;
    for p in pontos {
        if p.centavos < menor.centavos {
            menor = *p;
        }
        if p.centavos > maior.centavos {
            maior = *p;
        }
    }
    Some((menor, maior))
}

/// "R$ 1.249,90" a partir de centavos.
pub fn reais(centavos: i64) -> String {
    let negativo = centavos < 0;
    let abs = centavos.unsigned_abs();
    let inteiro = (abs / 100).to_string();
    let mut com_pontos = String::new();
    for (i, c) in inteiro.chars().enumerate() {
        if i > 0 && (inteiro.len() - i).is_multiple_of(3) {
            com_pontos.push('.');
        }
        com_pontos.push(c);
    }
    format!(
        "{}R$ {},{:02}",
        if negativo { "-" } else { "" },
        com_pontos,
        abs % 100
    )
}

/// Data civil (ano, mes, dia) a partir de dias desde 1970-01-01.
/// Algoritmo de Howard Hinnant (days_from_civil invertido).
pub fn data_civil(dias_desde_1970: i64) -> (i64, u32, u32) {
    let z = dias_desde_1970 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// "dd/mm/aaaa hh:mm" (UTC; na fase 0 os dados sao sinteticos).
pub fn data_hora(segundos: i64) -> String {
    let dia = segundos.div_euclid(86_400);
    let resto = segundos.rem_euclid(86_400);
    let (a, m, d) = data_civil(dia);
    format!(
        "{d:02}/{m:02}/{a} {:02}:{:02}",
        resto / 3600,
        (resto % 3600) / 60
    )
}

/// "dd/mm" para o eixo x, a partir de x em dias.
pub fn rotulo_eixo(x_dias: f64) -> String {
    let (_, m, d) = data_civil(x_dias.floor() as i64);
    format!("{d:02}/{m:02}")
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn reais_formata_milhar_e_centavos() {
        assert_eq!(reais(0), "R$ 0,00");
        assert_eq!(reais(5), "R$ 0,05");
        assert_eq!(reais(769), "R$ 7,69");
        assert_eq!(reais(124_990), "R$ 1.249,90");
        assert_eq!(reais(123_456_789), "R$ 1.234.567,89");
        assert_eq!(reais(-60), "-R$ 0,60");
    }

    #[test]
    fn data_civil_conhecidas() {
        assert_eq!(data_civil(0), (1970, 1, 1));
        assert_eq!(data_civil(-1), (1969, 12, 31));
        // 2024-02-29 = 19782 dias
        assert_eq!(data_civil(19_782), (2024, 2, 29));
        // 2026-12-16 = 20803 dias
        assert_eq!(data_civil(20_803), (2026, 12, 16));
    }

    #[test]
    fn data_hora_formata() {
        assert_eq!(
            data_hora(20_803 * 86_400 + 18 * 3600 + 40 * 60),
            "16/12/2026 18:40"
        );
    }

    #[test]
    fn historico_tem_tamanho_e_limites() {
        let h = gerar_historico(1000, 0, 42);
        assert_eq!(h.len(), 1000);
        assert!(h.iter().all(|p| (599..=1299).contains(&p.centavos)));
        assert!(
            h.windows(2)
                .all(|w| w[1].segundos - w[0].segundos == 8 * 3600)
        );
        // deterministico
        assert_eq!(h, gerar_historico(1000, 0, 42));
    }

    #[test]
    fn degraus_dobram_pontos_menos_um() {
        let h = gerar_historico(10, 0, 7);
        let d = degraus(&h);
        assert_eq!(d.len(), 19);
        // o segundo ponto mantem o preco anterior no novo x
        assert_eq!(d[1][1], h[0].centavos as f64 / 100.0);
        assert_eq!(d[1][0], d[2][0]);
    }

    #[test]
    fn extremos_acham_menor_e_maior() {
        let pts = [
            Ponto {
                segundos: 0,
                centavos: 500,
            },
            Ponto {
                segundos: 1,
                centavos: 300,
            },
            Ponto {
                segundos: 2,
                centavos: 900,
            },
            Ponto {
                segundos: 3,
                centavos: 300,
            },
        ];
        let (menor, maior) = extremos(&pts).unwrap();
        assert_eq!(menor.segundos, 1);
        assert_eq!(maior.centavos, 900);
        assert!(extremos(&[]).is_none());
    }
}
