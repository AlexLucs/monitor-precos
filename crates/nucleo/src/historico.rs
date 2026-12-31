//! Contas sobre o historico de precos de um produto.

/// Preco medio pelo tempo em que cada um valeu, em centavos. `pontos`: (instante em dias,
/// preco; None = sem preco), em ordem; cada ponto vale ate o seguinte e o ultimo ate `fim`.
/// O tempo sem preco nao conta. Sem nenhum intervalo de tempo, vale o ultimo preco.
pub fn media_no_tempo(pontos: &[(f64, Option<i64>)], fim: f64) -> Option<i64> {
    let (mut soma, mut tempo) = (0.0, 0.0);
    for (i, (x, preco)) in pontos.iter().enumerate() {
        let ate = pontos.get(i + 1).map_or(fim, |p| p.0);
        if let Some(v) = preco {
            let dura = (ate - x).max(0.0);
            soma += *v as f64 * dura;
            tempo += dura;
        }
    }
    if tempo > 0.0 {
        Some((soma / tempo).round() as i64)
    } else {
        pontos.iter().rev().find_map(|p| p.1)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn um_dia_de_oferta_quase_nao_muda_a_media() {
        // 29 dias a 10,00 e 1 dia a 5,00
        let p = [(0.0, Some(1000)), (10.0, Some(500)), (11.0, Some(1000))];
        assert_eq!(media_no_tempo(&p, 30.0), Some(983));
    }

    #[test]
    fn numero_de_checagens_nao_pesa() {
        // meio periodo em cada preco, com muito mais checagens no primeiro
        let mut p: Vec<(f64, Option<i64>)> =
            (0..100).map(|i| (i as f64 / 100.0, Some(1000))).collect();
        p.push((1.0, Some(2000)));
        assert_eq!(media_no_tempo(&p, 2.0), Some(1500));
    }

    #[test]
    fn tempo_sem_preco_nao_conta() {
        let p = [(0.0, Some(1000)), (1.0, None), (9.0, Some(2000))];
        assert_eq!(media_no_tempo(&p, 10.0), Some(1500));
        assert_eq!(media_no_tempo(&[(0.0, None)], 1.0), None);
        assert_eq!(media_no_tempo(&[], 1.0), None);
    }

    #[test]
    fn sem_duracao_vale_o_ultimo_preco() {
        assert_eq!(media_no_tempo(&[(3.0, Some(700))], 3.0), Some(700));
        // relogio atrasado nao da peso negativo
        assert_eq!(media_no_tempo(&[(3.0, Some(700))], 2.0), Some(700));
    }
}
