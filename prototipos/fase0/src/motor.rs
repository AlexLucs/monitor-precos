//! Motor simulado: uma thread que "checa" um preco a cada N segundos, avisa
//! pelo Windows quando ele muda e mede CPU e memoria. Nao depende da janela:
//! a prova e ele seguir funcionando com a janela escondida.

use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::grafico::reais;
use crate::plataforma;

const MAX_REGISTRO: usize = 200;

#[derive(Debug, Clone, Default)]
pub struct Estado {
    pub ligado: bool,
    pub intervalo_s: u64,
    pub avisar: bool,
    pub id_proprio: bool,
    pub checagens: u64,
    pub avisos_enviados: u64,
    pub preco_centavos: i64,
    /// CPU media do processo no ultimo intervalo de medida (% de um nucleo).
    pub cpu_pct: f32,
    pub memoria: u64,
    /// Quadros que a janela desenhou enquanto estava escondida.
    pub quadros_escondida: u64,
    pub registro: Vec<String>,
}

static ESTADO: Mutex<Option<Estado>> = Mutex::new(None);
static INICIO: OnceLock<Instant> = OnceLock::new();

pub fn inicio() -> Instant {
    *INICIO.get_or_init(Instant::now)
}

/// "mm:ss" (ou "h:mm:ss") desde o inicio do programa.
pub fn tempo_desde_inicio() -> String {
    let s = inicio().elapsed().as_secs();
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}

pub fn com_estado<R>(f: impl FnOnce(&mut Estado) -> R) -> Option<R> {
    let mut g = ESTADO.lock().ok()?;
    Some(f(g.get_or_insert_with(Estado::default)))
}

pub fn ler() -> Estado {
    com_estado(|e| e.clone()).unwrap_or_default()
}

/// Acrescenta uma linha ao registro (mais recente no fim).
pub fn registrar(texto: &str) {
    let linha = format!("[{}] {texto}", tempo_desde_inicio());
    com_estado(|e| {
        e.registro.push(linha);
        let n = e.registro.len();
        if n > MAX_REGISTRO {
            e.registro.drain(..n - MAX_REGISTRO);
        }
    });
}

/// Proximo preco simulado a partir do atual: muda ~1 em cada 3 checagens.
pub fn proximo_preco(atual: i64, sorteio: u64) -> i64 {
    if !sorteio.is_multiple_of(3) {
        return atual;
    }
    let passo = ((sorteio / 3) % 9) as i64 - 4; // -4..=4
    let passo = if passo == 0 { 1 } else { passo };
    (atual + passo * 10).clamp(599, 1299)
}

/// Texto do aviso, no formato pensado para o app real.
pub fn texto_aviso(novo: i64, anterior: i64) -> String {
    let dif = novo - anterior;
    let sentido = if dif < 0 { "caiu" } else { "subiu" };
    format!(
        "Produto de teste: {} ({} {})",
        reais(novo),
        sentido,
        reais(dif.abs())
    )
}

pub fn iniciar() {
    inicio();
    com_estado(|e| e.preco_centavos = 899);
    let _ = std::thread::Builder::new().name("motor".into()).spawn(laco);
}

fn laco() {
    let mut semente: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut proxima = Instant::now() + Duration::from_secs(5);
    let mut ultima_medida = (Instant::now(), plataforma::medir().unwrap_or_default());
    loop {
        std::thread::sleep(Duration::from_millis(500));

        // medida de CPU e memoria a cada ~5 s (independe da janela)
        if ultima_medida.0.elapsed() >= Duration::from_secs(5)
            && let Some(m) = plataforma::medir()
        {
            let dt = ultima_medida.0.elapsed().as_secs_f64();
            let cpu = (m.cpu_100ns.saturating_sub(ultima_medida.1.cpu_100ns)) as f64 / 1e7;
            com_estado(|e| {
                e.cpu_pct = (cpu / dt * 100.0) as f32;
                e.memoria = m.memoria;
            });
            ultima_medida = (Instant::now(), m);
        }

        let e = ler();
        if !e.ligado || Instant::now() < proxima {
            continue;
        }
        proxima = Instant::now() + Duration::from_secs(e.intervalo_s.max(1));

        semente ^= semente << 13;
        semente ^= semente >> 7;
        semente ^= semente << 17;
        let anterior = e.preco_centavos;
        let novo = proximo_preco(anterior, semente);
        com_estado(|e| {
            e.checagens += 1;
            e.preco_centavos = novo;
        });
        if novo == anterior {
            registrar(&format!("Checagem simulada: sem mudança ({})", reais(novo)));
        } else {
            let texto = texto_aviso(novo, anterior);
            registrar(&format!("Checagem simulada: {texto}"));
            if e.avisar {
                match plataforma::enviar_aviso("Preço mudou", &texto, e.id_proprio) {
                    Ok(()) => {
                        com_estado(|e| e.avisos_enviados += 1);
                    }
                    Err(err) => registrar(&format!("Falha ao enviar aviso: {err}")),
                }
            }
        }
        crate::sinal::acordar();
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn preco_so_muda_em_um_de_tres() {
        assert_eq!(proximo_preco(899, 1), 899);
        assert_eq!(proximo_preco(899, 2), 899);
        assert_ne!(proximo_preco(899, 3), 899);
    }

    #[test]
    fn preco_fica_nos_limites() {
        for s in 0..10_000u64 {
            let p = proximo_preco(599, s * 3);
            assert!((599..=1299).contains(&p));
            let p = proximo_preco(1299, s * 3);
            assert!((599..=1299).contains(&p));
        }
    }

    #[test]
    fn texto_do_aviso() {
        assert_eq!(
            texto_aviso(769, 829),
            "Produto de teste: R$ 7,69 (caiu R$ 0,60)"
        );
        assert_eq!(
            texto_aviso(1099, 999),
            "Produto de teste: R$ 10,99 (subiu R$ 1,00)"
        );
    }
}
