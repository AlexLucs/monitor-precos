//! Fase 5: agenda automatica. Uma thread so faz todas as checagens (agenda e "Checar
//! agora"), entao nunca ha duas ao mesmo tempo. Depois de cada rodada mostra os avisos
//! novos no Windows, juntando os que chegam dentro do tempo minimo entre avisos.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use dados::{AvisoDb, Banco};

use crate::checar::{Opcoes, checar};
use crate::tela::formulario::{AVISO_PADRAO, INTERVALO_PADRAO};

/// Chaves na tabela meta.
pub const META_INTERVALO: &str = "intervalo_geral_min";
pub const META_AVISO: &str = "intervalo_avisos_min";
pub const META_AVISOS_LIGADOS: &str = "avisos_ligados";
/// Avisos do Windows pausados ate (unix; "0" ou vazio = ligados). Gravado pela bandeja
/// e pelos Ajustes; vale tambem depois de reiniciar o app.
pub const META_PAUSA: &str = "avisos_pausados_ate";

/// Pausa (ate > agora) ou religa (0) os avisos: memoria, banco e log.
pub fn definir_pausa(banco: &std::path::Path, ate: i64) {
    crate::sistema::PAUSA_ATE.store(ate, std::sync::atomic::Ordering::SeqCst);
    crate::registro::gravar("avisos", &texto_pausa(ate));
    let banco = banco.to_path_buf();
    std::thread::spawn(move || match Banco::abrir(&banco) {
        Ok(b) => {
            if let Err(e) = b.gravar_meta(META_PAUSA, &ate.to_string()) {
                crate::registro::erro(&format!("gravar pausa: {e}"));
            }
        }
        Err(e) => crate::registro::erro(&format!("gravar pausa: {e}")),
    });
}

/// "pausados até 18/12 14:30", "pausados até religar" ou "ligados".
pub fn texto_pausa(ate: i64) -> String {
    match ate {
        i64::MAX => "pausados até religar".into(),
        t if t > 0 => format!(
            "pausados até {}",
            chrono::DateTime::from_timestamp(t, 0)
                .map(|d| d
                    .with_timezone(&chrono::Local)
                    .format("%d/%m %H:%M")
                    .to_string())
                .unwrap_or_default()
        ),
        _ => "ligados".into(),
    }
}

/// Ate quando os avisos estao pausados, lido do banco.
pub fn pausa_gravada(b: &Banco) -> i64 {
    b.meta(META_PAUSA)
        .ok()
        .flatten()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0)
}
const META_NOTIF_INICIO: &str = "notificacoes_desde";

const PASSO: Duration = Duration::from_secs(30);
/// Sem internet: espera antes de tentar de novo.
const ESPERA_SEM_REDE: i64 = 5 * 60;

/// Deslocamento fixo do produto dentro do intervalo (FNV-1a do codigo de barras), para
/// espalhar as checagens de forma previsivel.
pub fn deslocamento(barcode: &str, intervalo_s: i64) -> i64 {
    (nucleo::valores::fnv1a(barcode) % intervalo_s.max(1) as u64) as i64
}

/// Proximo horario (unix, s) do produto: o primeiro horario da sua grade
/// (deslocamento + k * intervalo) que fica a pelo menos meio intervalo da ultima checagem.
/// Nunca checado = agora.
pub fn proximo(barcode: &str, intervalo_min: i64, ultima: Option<i64>, agora: i64) -> i64 {
    let Some(u) = ultima else {
        return agora;
    };
    let iv = intervalo_min.max(1) * 60;
    let off = deslocamento(barcode, iv);
    let cedo = u + iv / 2;
    let k = (cedo - off).div_euclid(iv) + i64::from((cedo - off).rem_euclid(iv) != 0);
    off + k * iv
}

/// Produtos (barcode, intervalo proprio) vencidos agora.
pub fn vencidos(
    itens: &[(String, Option<i64>)],
    geral: i64,
    ultimas: &HashMap<String, i64>,
    agora: i64,
) -> Vec<String> {
    itens
        .iter()
        .filter(|(bc, iv)| {
            proximo(bc, iv.unwrap_or(geral), ultimas.get(bc).copied(), agora) <= agora
        })
        .map(|(bc, _)| bc.clone())
        .collect()
}

/// Horario da proxima checagem entre todos os produtos.
pub fn proxima_vez(
    itens: &[(String, Option<i64>)],
    geral: i64,
    ultimas: &HashMap<String, i64>,
    agora: i64,
) -> Option<i64> {
    itens
        .iter()
        .map(|(bc, iv)| proximo(bc, iv.unwrap_or(geral), ultimas.get(bc).copied(), agora))
        .min()
}

/// Titulo e texto da notificacao do Windows para os avisos juntados.
pub fn resumo_notificacao(avisos: &[AvisoDb]) -> Option<(String, String)> {
    match avisos {
        [] => None,
        [a] => Some((a.nome.clone(), a.texto.clone())),
        _ => {
            let mut nomes: Vec<&str> = Vec::new();
            for a in avisos {
                if !nomes.contains(&a.nome.as_str()) {
                    nomes.push(&a.nome);
                }
            }
            let titulo = if nomes.len() == 1 {
                format!("{}: {} avisos", nomes[0], avisos.len())
            } else {
                format!("{} produtos com novidade", nomes.len())
            };
            let mut linhas: Vec<String> = Vec::new();
            for a in avisos.iter().rev() {
                if linhas.len() == 3 {
                    break;
                }
                if !linhas
                    .iter()
                    .any(|l| l.starts_with(&format!("{}: ", a.nome)))
                {
                    linhas.push(format!("{}: {}", a.nome, a.texto));
                }
            }
            if nomes.len() > linhas.len() {
                linhas.push(format!("e mais {}", nomes.len() - linhas.len()));
            }
            Some((titulo, linhas.join("\n")))
        }
    }
}

fn unix(rfc: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(rfc)
        .ok()
        .map(|d| d.timestamp())
}

fn agora_unix() -> i64 {
    chrono::Local::now().timestamp()
}

/// O que a linha de status mostra de uma checagem.
#[derive(Debug, Clone, PartialEq)]
pub struct ResumoChecagem {
    /// "14:20".
    pub hora: String,
    pub automatica: bool,
    pub produtos: usize,
    pub quedas: usize,
    pub altas: usize,
    /// Outros avisos (campanha, sem estoque, volta).
    pub outros: usize,
    pub pedidos: usize,
    pub sem_resposta: usize,
    pub segundos: f64,
    /// Nenhuma loja respondeu: tenta de novo em 5 min.
    pub sem_rede: bool,
}

impl ResumoChecagem {
    /// Separa os avisos em quedas, altas e outros.
    pub fn contar(mut self, avisos: &[&nucleo::decisao::TipoAviso]) -> ResumoChecagem {
        use nucleo::decisao::TipoAviso;
        let (mut quedas, mut altas, mut outros) = (0, 0, 0);
        for a in avisos {
            match a {
                TipoAviso::Preco {
                    anterior: Some(x),
                    novo,
                } if novo < x => quedas += 1,
                TipoAviso::Preco {
                    anterior: Some(x),
                    novo,
                } if novo > x => altas += 1,
                _ => outros += 1,
            }
        }
        (self.quedas, self.altas, self.outros) = (quedas, altas, outros);
        self
    }

    /// Lado esquerdo da linha de status: "✔ 14:20 · 132 produtos · ▼2 ▲0 · ⚠1".
    pub fn curto(&self) -> String {
        let mut t = format!(
            "{} {} · {} {} · ▼{} ▲{}",
            if self.sem_rede { "⚠" } else { "✔" },
            self.hora,
            self.produtos,
            if self.produtos == 1 {
                "produto"
            } else {
                "produtos"
            },
            self.quedas,
            self.altas
        );
        if self.outros > 0 {
            t.push_str(&format!(" ★{}", self.outros));
        }
        if self.sem_rede {
            t.push_str(" · sem resposta, tento de novo em 5 min");
        } else if self.sem_resposta > 0 {
            t.push_str(&format!(" · ⚠{}", self.sem_resposta));
        }
        t
    }

    /// Detalhes ao passar o mouse.
    pub fn dica(&self) -> String {
        format!(
            "Checagem {} às {} ({:.1} s)\n{} produtos checados\n▼ {} quedas de preço · ▲ {} altas\n\
             ★ {} outros avisos (campanha, estoque)\n⚠ {} de {} pedidos sem resposta",
            if self.automatica {
                "automática"
            } else {
                "manual"
            },
            self.hora,
            self.segundos,
            self.produtos,
            self.quedas,
            self.altas,
            self.outros,
            self.sem_resposta,
            self.pedidos
        )
        .replace('.', ",")
    }

    /// Texto do log (como antes da 0.5.0).
    pub fn texto_log(&self) -> String {
        let avisos = self.quedas + self.altas + self.outros;
        format!(
            "{} {}: {} produtos, {} {} em {:.1} s{}",
            if self.automatica {
                "checagem automática"
            } else {
                "checagem"
            },
            self.hora,
            self.produtos,
            avisos,
            if avisos == 1 { "aviso" } else { "avisos" },
            self.segundos,
            if self.sem_rede {
                " (sem resposta; tento de novo em 5 min)"
            } else {
                ""
            }
        )
    }
}

/// Lado direito da linha de status: "próxima em 12 min (14:35)".
pub fn texto_proxima(proxima: Option<i64>, agora: i64) -> String {
    let Some(p) = proxima else {
        return "sem checagem agendada".into();
    };
    let hora = chrono::DateTime::from_timestamp(p, 0)
        .map(|d| d.with_timezone(&chrono::Local).format("%H:%M").to_string())
        .unwrap_or_default();
    let falta = p - agora;
    if falta <= 60 {
        return format!("próxima agora ({hora})");
    }
    let min = (falta + 59) / 60;
    let quanto = if min < 60 {
        format!("{min} min")
    } else if min < 24 * 60 {
        format!("{} h {} min", min / 60, min % 60)
    } else {
        let dia = chrono::DateTime::from_timestamp(p, 0)
            .map(|d| {
                d.with_timezone(&chrono::Local)
                    .format("%d/%m %H:%M")
                    .to_string()
            })
            .unwrap_or_default();
        return format!("próxima em {dia}");
    };
    format!("próxima em {quanto} ({hora})")
}

pub enum Pedido {
    /// "Checar agora": todos os ativos.
    ChecarTudo,
    /// Releia ajustes e produtos (algo mudou na janela).
    Acordar,
    /// Cheque logo estes produtos (lojas removidas ou desmarcadas mudaram o menor preco).
    Checar(Vec<String>),
}

pub enum Evento {
    /// Uma checagem comecou (true) ou terminou (false).
    Checando(bool),
    /// Resultado de uma checagem (para a linha de status).
    Checagem(Result<ResumoChecagem, String>),
    /// Texto para a linha de status: nada a checar ou falha da agenda.
    Recado(String),
    /// Proxima checagem prevista (unix) e avisos nao lidos.
    Situacao {
        proxima: Option<i64>,
        nao_lidos: i64,
    },
}

pub struct Agenda {
    pub tx: Sender<Pedido>,
}

impl Agenda {
    /// Inicia a thread. `ao_evento` recebe o que a janela e a bandeja mostram;
    /// `notificar` mostra a notificacao do Windows.
    pub fn iniciar(
        banco: PathBuf,
        ao_evento: impl Fn(Evento) + Send + 'static,
        notificar: impl Fn(&str, &str) -> Result<(), String> + Send + 'static,
    ) -> Agenda {
        let (tx, rx) = channel();
        std::thread::spawn(move || rodar(banco, rx, ao_evento, notificar));
        Agenda { tx }
    }
}

struct Estado {
    espera_ate: i64,
    ultimo_aviso: i64,
    /// Ja avisou na tela que nao ha loja ativa.
    sem_loja: bool,
}

const SEM_LOJA: &str = "nenhuma loja ativa: escolha as lojas na aba Lojas";
const SEM_PRODUTO: &str = "nenhum produto ativo para checar";

fn rodar(
    banco: PathBuf,
    rx: Receiver<Pedido>,
    ao_evento: impl Fn(Evento),
    notificar: impl Fn(&str, &str) -> Result<(), String>,
) {
    let mut e = Estado {
        espera_ate: 0,
        ultimo_aviso: 0,
        sem_loja: false,
    };
    // avisos de antes da agenda existir (importados, fases 3 e 4) nao viram notificacao
    if let Ok(mut b) = Banco::abrir(&banco)
        && matches!(b.meta(META_NOTIF_INICIO), Ok(None))
        && let Err(e) = b
            .marcar_notificados(None)
            .and_then(|_| b.gravar_meta(META_NOTIF_INICIO, &crate::banco::agora()))
    {
        crate::registro::erro(&format!("preparar avisos: {e}"));
    }
    let mut tudo = false;
    let mut extra: Vec<String> = Vec::new();
    let mut ultimo_erro: Option<String> = None;
    loop {
        // um panico (defeito do app) nao pode acabar com o monitoramento: vira erro na
        // tela e a proxima rodada tenta de novo (o detalhe vai para o falha.txt)
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            rodada(&banco, &mut e, tudo, &extra, &ao_evento, &notificar)
        }))
        .unwrap_or_else(|_| Err("falha interna; veja o arquivo falha.txt".into()));
        match r {
            Ok(()) => ultimo_erro = None,
            Err(m) => {
                // a mesma falha a cada 30 s vai uma vez so para o log
                let nova = ultimo_erro.as_ref() != Some(&m);
                if nova {
                    crate::registro::erro(&format!("agenda: {m}"));
                }
                if nova || tudo {
                    ao_evento(Evento::Recado(format!("a checagem falhou: {m}")));
                }
                ultimo_erro = Some(m);
            }
        }
        if tudo {
            // libera o botao "Checar agora" em qualquer caso
            ao_evento(Evento::Checando(false));
        }
        tudo = false;
        extra.clear();
        let mut receber = |p: Pedido| match p {
            Pedido::ChecarTudo => tudo = true,
            Pedido::Acordar => {}
            Pedido::Checar(v) => extra.extend(v),
        };
        match rx.recv_timeout(PASSO) {
            Ok(p) => receber(p),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        // junta pedidos acumulados
        while let Ok(p) = rx.try_recv() {
            receber(p);
        }
    }
}

fn rodada(
    banco: &std::path::Path,
    e: &mut Estado,
    tudo: bool,
    extra: &[String],
    ao_evento: &impl Fn(Evento),
    notificar: &impl Fn(&str, &str) -> Result<(), String>,
) -> Result<(), String> {
    let b = Banco::abrir(banco)?;
    let geral = num_meta(&b, META_INTERVALO, INTERVALO_PADRAO);
    let itens: Vec<(String, Option<i64>)> = b
        .produtos_gerenciar()?
        .into_iter()
        .filter(|p| p.produto.ativo)
        .map(|p| (p.produto.barcode, p.intervalo_min))
        .collect();
    let ultimas = |b: &Banco| -> Result<HashMap<String, i64>, String> {
        Ok(b.ultimas_checagens()?
            .into_iter()
            .filter_map(|(k, v)| unix(&v).map(|t| (k, t)))
            .collect())
    };
    let agora = agora_unix();
    let tem_loja = b.lojas()?.iter().any(|l| l.ativa);
    if tudo && itens.is_empty() {
        ao_evento(Evento::Recado(SEM_PRODUTO.into()));
    } else if !tem_loja && !itens.is_empty() && (tudo || !e.sem_loja) {
        ao_evento(Evento::Recado(SEM_LOJA.into()));
    }
    e.sem_loja = !tem_loja && !itens.is_empty();
    let alvo: Vec<String> = if !tem_loja {
        // sem loja nao ha o que perguntar: nada de pedido nem de checagem vazia no banco
        Vec::new()
    } else if tudo {
        itens.iter().map(|(bc, _)| bc.clone()).collect()
    } else {
        let mut v = if agora >= e.espera_ate {
            vencidos(&itens, geral, &ultimas(&b)?, agora)
        } else {
            Vec::new()
        };
        // pedidos da janela (lojas tiradas): so produtos ativos, sem repetir
        for bc in extra {
            if itens.iter().any(|(i, _)| i == bc) && !v.contains(bc) {
                v.push(bc.clone());
            }
        }
        v
    };
    drop(b);
    if !alvo.is_empty() {
        ao_evento(Evento::Checando(true));
        let r = checar(&Opcoes {
            banco: Some(banco.to_path_buf()),
            so: (!tudo).then(|| alvo.clone()),
            agenda: !tudo,
            ..Opcoes::default()
        });
        if crate::registro::ligado() {
            match &r {
                Ok(r) => {
                    for p in &r.produtos {
                        crate::registro::checagem(&format!(
                            "{} ({}): {:?}, menor {}",
                            p.nome,
                            p.barcode,
                            p.decisao.motivo,
                            p.resumo
                                .menor
                                .map(|c| format!("R$ {}", nucleo::valores::reais(c)))
                                .unwrap_or_else(|| "sem preço".into())
                        ));
                    }
                    for a in &r.avisos {
                        crate::registro::gravar("aviso", a);
                    }
                }
                Err(e) => crate::registro::erro(&format!("checagem: {e}")),
            }
        }
        let texto = r.map(|r| {
            let sem_rede = !r.produtos.is_empty()
                && r.produtos
                    .iter()
                    .all(|p| p.decisao.motivo == nucleo::decisao::Motivo::SemDados);
            if sem_rede {
                e.espera_ate = agora_unix() + ESPERA_SEM_REDE;
            }
            let avisos: Vec<&nucleo::decisao::TipoAviso> = r
                .produtos
                .iter()
                .flat_map(|p| p.decisao.avisos.iter())
                .collect();
            ResumoChecagem {
                hora: chrono::Local::now().format("%H:%M").to_string(),
                automatica: !tudo,
                produtos: r.produtos.len(),
                quedas: 0,
                altas: 0,
                outros: 0,
                pedidos: r.etapas.pedidos,
                sem_resposta: r.etapas.erros,
                segundos: r.tempo.as_secs_f64(),
                sem_rede,
            }
            .contar(&avisos)
        });
        if texto.is_err() {
            e.espera_ate = agora_unix() + ESPERA_SEM_REDE;
        }
        if let Ok(t) = &texto {
            crate::registro::checagem(&t.texto_log());
        }
        ao_evento(Evento::Checagem(texto));
        ao_evento(Evento::Checando(false));
    }
    let mut b = Banco::abrir(banco)?;
    // avisos do Windows
    let agora = agora_unix();
    let minimo = num_meta(&b, META_AVISO, AVISO_PADRAO) * 60;
    let ligados = b.meta(META_AVISOS_LIGADOS)?.as_deref() != Some("0");
    if agora - e.ultimo_aviso >= minimo {
        let pend = b.avisos_pendentes()?;
        if !pend.is_empty() {
            if ligados
                && agora >= pausa_gravada(&b)
                && let Some((t, c)) = resumo_notificacao(&pend)
            {
                // o aviso continua na aba Avisos mesmo se o Windows recusar a notificacao
                if let Err(m) = notificar(&t, &c) {
                    crate::registro::erro(&format!("notificação do Windows: {m}"));
                }
                e.ultimo_aviso = agora;
            }
            let ids: Vec<i64> = pend.iter().map(|a| a.id).collect();
            b.marcar_notificados(Some(&ids))?;
        }
    }
    let proxima = if tem_loja {
        proxima_vez(&itens, geral, &ultimas(&b)?, agora)
    } else {
        None
    };
    ao_evento(Evento::Situacao {
        proxima: proxima.map(|p| p.max(e.espera_ate)),
        nao_lidos: b.nao_lidos()?,
    });
    Ok(())
}

fn num_meta(b: &Banco, chave: &str, padrao: i64) -> i64 {
    b.meta(chave)
        .ok()
        .flatten()
        .and_then(|v| v.parse().ok())
        .unwrap_or(padrao)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn resumo_da_checagem_para_o_status() {
        use nucleo::decisao::TipoAviso;
        let q = TipoAviso::Preco {
            anterior: Some(1000),
            novo: 900,
        };
        let a = TipoAviso::Preco {
            anterior: Some(900),
            novo: 950,
        };
        let n = TipoAviso::Preco {
            anterior: None,
            novo: 950,
        };
        let c = TipoAviso::CampanhaNova { titulos: vec![] };
        let base = |produtos, pedidos, sem_resposta, segundos, automatica, sem_rede, hora: &str| {
            ResumoChecagem {
                hora: hora.into(),
                automatica,
                produtos,
                quedas: 0,
                altas: 0,
                outros: 0,
                pedidos,
                sem_resposta,
                segundos,
                sem_rede,
            }
        };
        let r = base(132, 14, 1, 3.24, true, false, "14:20").contar(&[&q, &q, &a, &n, &c]);
        assert_eq!((r.quedas, r.altas, r.outros), (2, 1, 2));
        assert_eq!(r.curto(), "✔ 14:20 · 132 produtos · ▼2 ▲1 ★2 · ⚠1");
        assert!(r.dica().contains("1 de 14 pedidos sem resposta"));
        assert!(r.dica().contains("3,2 s"));
        assert_eq!(
            r.texto_log(),
            "checagem automática 14:20: 132 produtos, 5 avisos em 3.2 s"
        );
        let s = base(1, 4, 4, 1.0, false, true, "09:05").contar(&[]);
        assert_eq!(
            s.curto(),
            "⚠ 09:05 · 1 produto · ▼0 ▲0 · sem resposta, tento de novo em 5 min"
        );
    }

    #[test]
    fn texto_da_proxima_checagem() {
        assert_eq!(texto_proxima(None, 0), "sem checagem agendada");
        let agora = 1_766_000_000;
        assert!(texto_proxima(Some(agora + 30), agora).starts_with("próxima agora"));
        assert!(texto_proxima(Some(agora + 12 * 60), agora).starts_with("próxima em 12 min ("));
        assert!(texto_proxima(Some(agora + 125 * 60), agora).starts_with("próxima em 2 h 5 min ("));
        assert!(texto_proxima(Some(agora + 3 * 86_400), agora).starts_with("próxima em "));
    }

    #[test]
    fn grade_previsivel_e_espalhada() {
        let iv = 60;
        let a = proximo("789", iv, Some(1_000_000), 0);
        let off = deslocamento("789", iv * 60);
        assert_eq!((a - off) % 3600, 0, "cai na grade do produto");
        assert!((1_000_000 + 1800..1_000_000 + 1800 + 3600).contains(&a));
        // a seguinte fica exatamente um intervalo depois
        assert_eq!(proximo("789", iv, Some(a), 0), a + 3600);
        // produtos diferentes caem em minutos diferentes
        assert_ne!(deslocamento("789", 3600), deslocamento("790", 3600));
        assert_eq!(proximo("x", iv, None, 42), 42, "nunca checado vence ja");
    }

    #[test]
    fn vencidos_usa_intervalo_proprio_ou_geral() {
        let itens = vec![("a".to_string(), None), ("b".to_string(), Some(5))];
        let mut ult = HashMap::new();
        ult.insert("a".to_string(), 0);
        ult.insert("b".to_string(), 0);
        let agora = 20 * 60;
        // geral 60 min: "a" ainda nao venceu; "b" (5 min) sim
        assert_eq!(vencidos(&itens, 60, &ult, agora), ["b"]);
        assert!(proxima_vez(&itens, 60, &ult, agora).is_some());
    }

    fn av(id: i64, nome: &str, texto: &str) -> AvisoDb {
        AvisoDb {
            id,
            barcode: nome.into(),
            nome: nome.into(),
            quando: String::new(),
            tipo: "preco".into(),
            anterior: None,
            novo: None,
            texto: texto.into(),
            lido: false,
        }
    }

    #[test]
    fn resumo_junta_os_avisos() {
        assert_eq!(resumo_notificacao(&[]), None);
        assert_eq!(
            resumo_notificacao(&[av(1, "Coca", "R$ 9 → R$ 8")]),
            Some(("Coca".into(), "R$ 9 → R$ 8".into()))
        );
        let v: Vec<AvisoDb> = (0..6).map(|i| av(i, &format!("P{i}"), "x")).collect();
        let (t, c) = resumo_notificacao(&v).expect("resumo");
        assert_eq!(t, "6 produtos com novidade");
        assert_eq!(c, "P5: x\nP4: x\nP3: x\ne mais 3");
    }

    /// Roda "Checar agora" uma vez e devolve os eventos ate a agenda parar.
    fn eventos_de_checar_agora(preparar: impl FnOnce(&mut Banco)) -> (PathBuf, Vec<String>) {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let arq = std::env::temp_dir()
            .join(format!("mp-agenda-{}-{n}", std::process::id()))
            .join("m.db");
        preparar(&mut Banco::abrir(&arq).unwrap());
        let (tx, rx) = channel();
        let eventos = std::cell::RefCell::new(Vec::new());
        tx.send(Pedido::ChecarTudo).unwrap();
        drop(tx);
        rodar(
            arq.clone(),
            rx,
            |e| {
                eventos.borrow_mut().push(match e {
                    Evento::Checando(b) => format!("checando {b}"),
                    Evento::Checagem(_) => "checagem".into(),
                    Evento::Recado(t) => t,
                    Evento::Situacao { proxima, .. } => format!("proxima {}", proxima.is_some()),
                })
            },
            |_, _| Ok(()),
        );
        (arq, eventos.into_inner())
    }

    #[test]
    fn checar_agora_sem_produto_libera_o_botao() {
        let (arq, ev) = eventos_de_checar_agora(|_| {});
        assert_eq!(
            ev,
            [
                "proxima false",
                SEM_PRODUTO,
                "proxima false",
                "checando false"
            ]
        );
        let _ = std::fs::remove_dir_all(arq.parent().unwrap());
    }

    #[test]
    fn sem_loja_ativa_avisa_e_nao_grava_checagem() {
        let (arq, ev) = eventos_de_checar_agora(|b| {
            b.adicionar_produto(
                &dados::ProdutoDb {
                    barcode: "111".into(),
                    nome: "X".into(),
                    medida: None,
                    alvo: None,
                    ativo: true,
                },
                None,
            )
            .unwrap();
        });
        assert_eq!(
            ev,
            [
                SEM_LOJA,
                "proxima false",
                SEM_LOJA,
                "proxima false",
                "checando false"
            ]
        );
        let b = Banco::abrir(&arq).unwrap();
        assert_eq!(b.contar("checagens").unwrap(), 0);
        let _ = std::fs::remove_dir_all(arq.parent().unwrap());
    }

    #[test]
    fn banco_com_erro_aparece_na_tela_e_libera_o_botao() {
        // a "pasta" do banco e um arquivo: nao abre
        let arq = std::env::temp_dir().join(format!("mp-agenda-ruim-{}", std::process::id()));
        std::fs::write(&arq, b"x").unwrap();
        let (tx, rx) = channel();
        tx.send(Pedido::ChecarTudo).unwrap();
        drop(tx);
        let n = std::cell::RefCell::new((0, false));
        rodar(
            arq.join("m.db"),
            rx,
            |e| match e {
                Evento::Recado(t) => {
                    assert!(t.starts_with("a checagem falhou: "), "{t}");
                    n.borrow_mut().0 += 1;
                }
                Evento::Checando(false) => n.borrow_mut().1 = true,
                _ => {}
            },
            |_, _| Ok(()),
        );
        assert_eq!(*n.borrow(), (2, true));
        let _ = std::fs::remove_file(&arq);
    }
}
