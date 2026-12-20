//! Numeros para a aba Estatisticas: so leitura do que ja esta gravado.

use rusqlite::params;

use crate::banco::{Banco, Res, erro};

/// Checagens de um dia: (dia "AAAA-MM-DD", total, com falha geral).
pub type Dia = (String, i64, i64);

/// Uma mudanca de preco marcante: (nome, anterior, novo, quando).
pub type Mudanca = (String, i64, i64, String);

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Estatisticas {
    pub checagens: i64,
    pub checagens_periodo: i64,
    pub por_dia: Vec<Dia>,
    /// Duracao media de uma checagem no periodo, em segundos.
    pub duracao_media: Option<f64>,
    /// Checagens do periodo em que todos os pedidos falharam.
    pub falhas_periodo: i64,
    pub pedidos_periodo: i64,
    pub erros_periodo: i64,
    pub produtos_ativos: i64,
    pub lojas_ativas: i64,
    pub quedas_periodo: i64,
    pub altas_periodo: i64,
    pub maior_queda: Option<Mudanca>,
    pub maior_alta: Option<Mudanca>,
    /// Produto com mais mudancas no periodo: (nome, mudancas).
    pub mais_mudou: Option<(String, i64)>,
    pub avisos: i64,
    pub nao_lidos: i64,
    pub notificados: i64,
    pub primeira: Option<String>,
}

impl Banco {
    /// Periodo de `desde` a `ate`, inclusive, "AAAA-MM-DD" (comparado com o comeco das datas).
    pub fn estatisticas(&self, desde: &str, ate: &str) -> Res<Estatisticas> {
        let c = &self.con;
        let um = |sql: &str| -> Res<i64> {
            c.query_row(sql, params![desde, ate], |r| r.get::<_, Option<i64>>(0))
                .map(|v| v.unwrap_or(0))
                .map_err(erro)
        };
        let mut e = Estatisticas {
            checagens: um("SELECT COUNT(*) FROM checagens WHERE ?1 = ?1 AND ?2 = ?2")?,
            checagens_periodo: um(
                "SELECT COUNT(*) FROM checagens WHERE substr(inicio,1,10) BETWEEN ?1 AND ?2",
            )?,
            falhas_periodo: um(
                "SELECT COUNT(*) FROM checagens WHERE substr(inicio,1,10) BETWEEN ?1 AND ?2 \
                 AND pedidos > 0 AND erros >= pedidos",
            )?,
            pedidos_periodo: um(
                "SELECT SUM(pedidos) FROM checagens WHERE substr(inicio,1,10) BETWEEN ?1 AND ?2",
            )?,
            erros_periodo: um(
                "SELECT SUM(erros) FROM checagens WHERE substr(inicio,1,10) BETWEEN ?1 AND ?2",
            )?,
            produtos_ativos: um(
                "SELECT COUNT(*) FROM produtos WHERE ativo = 1 AND removido = 0 AND ?1 = ?1 AND ?2 = ?2",
            )?,
            lojas_ativas: um("SELECT COUNT(*) FROM lojas WHERE ativa = 1 AND ?1 = ?1 AND ?2 = ?2")?,
            quedas_periodo: um(
                "SELECT COUNT(*) FROM avisos WHERE substr(quando,1,10) BETWEEN ?1 AND ?2 \
                 AND anterior IS NOT NULL AND novo IS NOT NULL AND novo < anterior",
            )?,
            altas_periodo: um(
                "SELECT COUNT(*) FROM avisos WHERE substr(quando,1,10) BETWEEN ?1 AND ?2 \
                 AND anterior IS NOT NULL AND novo IS NOT NULL AND novo > anterior",
            )?,
            avisos: um("SELECT COUNT(*) FROM avisos WHERE ?1 = ?1 AND ?2 = ?2")?,
            nao_lidos: um("SELECT COUNT(*) FROM avisos WHERE lido = 0 AND ?1 = ?1 AND ?2 = ?2")?,
            notificados: um(
                "SELECT COUNT(*) FROM avisos WHERE notificado = 1 AND ?1 = ?1 AND ?2 = ?2",
            )?,
            ..Estatisticas::default()
        };
        e.duracao_media = c
            .query_row(
                "SELECT AVG((julianday(fim) - julianday(inicio)) * 86400.0) FROM checagens \
                 WHERE substr(inicio,1,10) BETWEEN ?1 AND ?2 AND origem <> 'importada'",
                params![desde, ate],
                |r| r.get::<_, Option<f64>>(0),
            )
            .map_err(erro)?;
        e.primeira = c
            .query_row("SELECT MIN(inicio) FROM checagens", [], |r| {
                r.get::<_, Option<String>>(0)
            })
            .map_err(erro)?;
        let mut s = c
            .prepare(
                "SELECT substr(inicio,1,10) d, COUNT(*), \
                 SUM(CASE WHEN pedidos > 0 AND erros >= pedidos THEN 1 ELSE 0 END) \
                 FROM checagens WHERE substr(inicio,1,10) BETWEEN ?1 AND ?2 GROUP BY d ORDER BY d",
            )
            .map_err(erro)?;
        e.por_dia = s
            .query_map(params![desde, ate], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .map_err(erro)?
            .collect::<Result<_, _>>()
            .map_err(erro)?;
        let mudanca = |ordem: &str| -> Res<Option<Mudanca>> {
            let sql = format!(
                "SELECT COALESCE(p.nome, a.barcode), a.anterior, a.novo, a.quando FROM avisos a \
                 LEFT JOIN produtos p ON p.barcode = a.barcode \
                 WHERE substr(a.quando,1,10) BETWEEN ?1 AND ?2 AND a.anterior > 0 AND a.novo IS NOT NULL \
                 AND a.novo {ordem} a.anterior \
                 ORDER BY ABS(a.novo - a.anterior) * 1.0 / a.anterior DESC LIMIT 1"
            );
            match c.query_row(&sql, params![desde, ate], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            }) {
                Ok(m) => Ok(Some(m)),
                Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
                Err(x) => Err(erro(x)),
            }
        };
        e.maior_queda = mudanca("<")?;
        e.maior_alta = mudanca(">")?;
        e.mais_mudou = match c.query_row(
            "SELECT COALESCE(p.nome, a.barcode), COUNT(*) n FROM avisos a \
             LEFT JOIN produtos p ON p.barcode = a.barcode \
             WHERE substr(a.quando,1,10) BETWEEN ?1 AND ?2 AND a.anterior IS NOT NULL AND a.novo IS NOT NULL \
             AND a.novo <> a.anterior GROUP BY a.barcode ORDER BY n DESC LIMIT 1",
            params![desde, ate],
            |r| Ok((r.get(0)?, r.get(1)?)),
        ) {
            Ok(m) => Some(m),
            Err(rusqlite::Error::QueryReturnedNoRows) => None,
            Err(x) => return Err(erro(x)),
        };
        Ok(e)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::banco::{NovaChecagem, Origem};

    #[test]
    fn conta_checagens_falhas_e_mudancas() {
        let arq = std::env::temp_dir().join(format!("dados-est-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&arq);
        let mut b = Banco::abrir(&arq).expect("abre");
        let vazio = b.estatisticas("2026-12-01", "9999-12-31").expect("vazio");
        assert_eq!(vazio.checagens, 0);
        assert_eq!(vazio.duracao_media, None);
        assert_eq!(vazio.maior_queda, None);
        let ch = |inicio: &str, fim: &str, erros: u32| NovaChecagem {
            inicio: inicio.into(),
            fim: fim.into(),
            origem: Origem::Manual,
            modo: "agrupado".into(),
            pedidos: 2,
            repetidos: 0,
            erros,
            resultados: vec![],
        };
        let a = b
            .gravar_checagem(&ch(
                "2026-11-20T08:00:00-03:00",
                "2026-11-20T08:00:02-03:00",
                0,
            ))
            .unwrap();
        b.gravar_checagem(&ch(
            "2026-12-16T08:00:00-03:00",
            "2026-12-16T08:00:04-03:00",
            0,
        ))
        .unwrap();
        b.gravar_checagem(&ch(
            "2026-12-16T09:00:00-03:00",
            "2026-12-16T09:00:02-03:00",
            2,
        ))
        .unwrap();
        b.con
            .execute_batch(&format!(
                "INSERT INTO produtos (barcode, nome) VALUES ('1', 'Leite');
                 INSERT INTO avisos (checagem, barcode, quando, tipo, anterior, novo, texto, lido)
                 VALUES ({a}, '1', '2026-12-10T08:00', 'mudou', 1000, 800, 'x', 1),
                        ({a}, '1', '2026-12-11T08:00', 'mudou', 800, 900, 'x', 0),
                        ({a}, '1', '2026-11-11T08:00', 'mudou', 900, 100, 'x', 0);"
            ))
            .unwrap();
        let e = b.estatisticas("2026-12-01", "9999-12-31").expect("le");
        assert_eq!(
            (e.checagens, e.checagens_periodo, e.falhas_periodo),
            (3, 2, 1)
        );
        assert_eq!((e.pedidos_periodo, e.erros_periodo), (4, 2));
        assert_eq!(
            e.por_dia,
            vec![("2026-12-16".to_string(), 2, 1)],
            "so os dias do periodo"
        );
        let d = e.duracao_media.unwrap();
        assert!((d - 3.0).abs() < 0.01, "{d}");
        assert_eq!((e.quedas_periodo, e.altas_periodo), (1, 1));
        assert_eq!(
            e.maior_queda,
            Some(("Leite".into(), 1000, 800, "2026-12-10T08:00".into())),
            "a queda de novembro fica fora"
        );
        assert_eq!(e.mais_mudou, Some(("Leite".into(), 2)));
        assert_eq!((e.avisos, e.nao_lidos), (3, 2));
        assert_eq!(e.primeira.as_deref(), Some("2026-11-20T08:00:00-03:00"));
        // um dia so: so a queda do dia 10 e nenhuma checagem
        let d10 = b.estatisticas("2026-12-10", "2026-12-10").expect("dia");
        assert_eq!((d10.quedas_periodo, d10.altas_periodo), (1, 0));
        assert_eq!((d10.checagens_periodo, d10.checagens), (0, 3));
        assert!(d10.por_dia.is_empty());
        let _ = std::fs::remove_file(&arq);
    }
}
