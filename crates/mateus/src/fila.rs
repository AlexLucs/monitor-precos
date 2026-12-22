//! Fila de pedidos: no maximo N ao mesmo tempo, atraso aleatorio (jitter) antes de
//! cada um, ordem embaralhada e teto de pedidos por minuto.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Ritmo dos pedidos ao site (decidido no desenho da fase 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ritmo {
    pub max_simultaneos: usize,
    pub jitter_max: Duration,
    pub max_por_minuto: u32,
}

impl Default for Ritmo {
    fn default() -> Self {
        Ritmo {
            max_simultaneos: 4,
            jitter_max: Duration::from_millis(1500),
            max_por_minuto: 60,
        }
    }
}

/// Gerador pseudoaleatorio xorshift (sem dependencia externa).
#[derive(Debug, Clone)]
pub struct Sorteio(pub u64);

impl Sorteio {
    pub fn do_relogio() -> Sorteio {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9e37_79b9_7f4a_7c15);
        Sorteio(n | 1)
    }

    pub fn proximo(&mut self) -> u64 {
        let mut x = self.0.max(1);
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// Duracao em [0, max].
    pub fn atraso(&mut self, max: Duration) -> Duration {
        let ms = max.as_millis() as u64;
        Duration::from_millis(self.proximo() % (ms + 1))
    }

    /// Fisher-Yates.
    pub fn embaralhar<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = (self.proximo() % (i as u64 + 1)) as usize;
            v.swap(i, j);
        }
    }
}

/// Janela deslizante de 60 s: quantos pedidos ja sairam e quando o proximo pode sair.
#[derive(Debug)]
pub struct Limitador {
    max_por_minuto: u32,
    saidas: VecDeque<Instant>,
}

impl Limitador {
    pub fn novo(max_por_minuto: u32) -> Limitador {
        Limitador {
            max_por_minuto,
            saidas: VecDeque::new(),
        }
    }

    /// Reserva uma saida em `agora`; devolve quanto esperar antes de sair (zero = ja).
    pub fn reservar(&mut self, agora: Instant) -> Duration {
        const JANELA: Duration = Duration::from_secs(60);
        while self
            .saidas
            .front()
            .is_some_and(|t| agora.saturating_duration_since(*t) >= JANELA)
        {
            self.saidas.pop_front();
        }
        let mut saida = agora;
        if self.max_por_minuto > 0
            && self.saidas.len() >= self.max_por_minuto as usize
            && let Some(primeira) = self
                .saidas
                .get(self.saidas.len() - self.max_por_minuto as usize)
        {
            saida = saida.max(*primeira + JANELA);
        }
        self.saidas.push_back(saida);
        saida - agora
    }
}

/// Executa `f` em cada tarefa respeitando o ritmo. Um resultado por tarefa, na ordem de
/// entrada (None = a tarefa nao terminou). O `limitador` e de quem chama: etapas seguidas
/// da mesma consulta dividem o mesmo teto por minuto.
/// Esperas que passariam do `prazo` sao cortadas (a tarefa roda e falha pelo prazo).
pub fn despachar<T: Send, R: Send>(
    tarefas: Vec<T>,
    ritmo: &Ritmo,
    limitador: &Mutex<Limitador>,
    sorteio: &mut Sorteio,
    prazo: Instant,
    f: impl Fn(T) -> R + Sync,
) -> Vec<Option<R>> {
    let n = tarefas.len();
    let mut fila: Vec<(usize, Duration, T)> = tarefas
        .into_iter()
        .enumerate()
        .map(|(i, t)| (i, sorteio.atraso(ritmo.jitter_max), t))
        .collect();
    sorteio.embaralhar(&mut fila);
    fila.reverse(); // pop() tira do fim: mantem a ordem embaralhada
    let fila = Mutex::new(fila);
    let resultados: Mutex<Vec<Option<R>>> = Mutex::new((0..n).map(|_| None).collect());
    let trabalhadores = ritmo.max_simultaneos.max(1).min(n);
    std::thread::scope(|s| {
        for _ in 0..trabalhadores {
            s.spawn(|| {
                loop {
                    let proxima = match fila.lock() {
                        Ok(mut q) => q.pop(),
                        Err(_) => None,
                    };
                    let Some((i, jitter, tarefa)) = proxima else {
                        break;
                    };
                    let espera_teto = match limitador.lock() {
                        Ok(mut l) => l.reservar(Instant::now() + jitter),
                        Err(_) => Duration::ZERO,
                    };
                    let espera =
                        (jitter + espera_teto).min(prazo.saturating_duration_since(Instant::now()));
                    std::thread::sleep(espera);
                    let r = f(tarefa);
                    if let Ok(mut v) = resultados.lock() {
                        v[i] = Some(r);
                    }
                }
            });
        }
    });
    // trava envenenada (panico numa tarefa): vale o que ja foi guardado
    resultados.into_inner().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn jitter_dentro_do_limite_e_variado() {
        let mut s = Sorteio(1);
        let max = Duration::from_millis(1500);
        let v: Vec<Duration> = (0..200).map(|_| s.atraso(max)).collect();
        assert!(v.iter().all(|d| *d <= max));
        assert!(v.iter().any(|d| *d != v[0]));
        assert!(v.iter().any(|d| *d > Duration::from_millis(1000)));
        assert!(v.iter().any(|d| *d < Duration::from_millis(500)));
    }

    #[test]
    fn embaralhar_mantem_os_itens() {
        let mut s = Sorteio(7);
        let mut v: Vec<u32> = (0..50).collect();
        s.embaralhar(&mut v);
        assert_ne!(v, (0..50).collect::<Vec<_>>());
        v.sort();
        assert_eq!(v, (0..50).collect::<Vec<_>>());
    }

    #[test]
    fn teto_por_minuto_faz_o_sexto_esperar_a_janela() {
        let mut l = Limitador::novo(5);
        let t0 = Instant::now();
        for i in 0..5 {
            assert_eq!(l.reservar(t0 + Duration::from_secs(i)), Duration::ZERO);
        }
        // o sexto, aos 10 s, espera ate 60 s depois do primeiro
        assert_eq!(
            l.reservar(t0 + Duration::from_secs(10)),
            Duration::from_secs(50)
        );
        // depois da janela, libera de novo
        assert_eq!(l.reservar(t0 + Duration::from_secs(200)), Duration::ZERO);
    }

    #[test]
    fn fila_respeita_limite_e_devolve_na_ordem() {
        let agora = AtomicUsize::new(0);
        let maximo = AtomicUsize::new(0);
        let ordem = Mutex::new(Vec::new());
        let ritmo = Ritmo {
            max_simultaneos: 4,
            jitter_max: Duration::from_millis(5),
            max_por_minuto: 1000,
        };
        let r = despachar(
            (0..30).collect(),
            &ritmo,
            &Mutex::new(Limitador::novo(ritmo.max_por_minuto)),
            &mut Sorteio(3),
            Instant::now() + Duration::from_secs(30),
            |i: u32| {
                let n = agora.fetch_add(1, Ordering::SeqCst) + 1;
                maximo.fetch_max(n, Ordering::SeqCst);
                ordem.lock().unwrap().push(i);
                std::thread::sleep(Duration::from_millis(10));
                agora.fetch_sub(1, Ordering::SeqCst);
                i * 2
            },
        );
        assert_eq!(r, (0..30).map(|i| Some(i * 2)).collect::<Vec<_>>());
        let m = maximo.load(Ordering::SeqCst);
        assert!((2..=4).contains(&m), "maximo simultaneo {m}");
        assert_ne!(*ordem.lock().unwrap(), (0..30).collect::<Vec<_>>());
    }

    #[test]
    fn etapas_seguidas_dividem_o_teto_por_minuto() {
        let ritmo = Ritmo {
            max_simultaneos: 2,
            jitter_max: Duration::ZERO,
            max_por_minuto: 3,
        };
        let limitador = Mutex::new(Limitador::novo(3));
        let inicio = Instant::now();
        let prazo = inicio + Duration::from_millis(300);
        for _ in 0..2 {
            despachar(
                vec![1, 2, 3],
                &ritmo,
                &limitador,
                &mut Sorteio(1),
                prazo,
                |x| x,
            );
        }
        // a segunda etapa ja comeca com o teto gasto e espera ate o prazo
        assert!(inicio.elapsed() >= Duration::from_millis(290));
    }

    #[test]
    fn fila_vazia() {
        let r: Vec<Option<u8>> = despachar(
            Vec::<u8>::new(),
            &Ritmo::default(),
            &Mutex::new(Limitador::novo(1)),
            &mut Sorteio(1),
            Instant::now(),
            |x| x,
        );
        assert!(r.is_empty());
    }
}
