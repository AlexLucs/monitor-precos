//! O que as abas Ajustes, Estatisticas e Sobre mostram do disco e do registro do Windows.
//! Lido numa thread quando a aba abre e de tempos em tempos enquanto ela esta na tela;
//! nada e lido em outra aba, com a janela minimizada ou escondida na bandeja.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui;

use super::{Aba, App, Msg};

/// Intervalo entre leituras com a aba aberta.
const RELER: Duration = Duration::from_secs(10);
/// Linhas de erro do log mostradas nas Estatisticas.
const ERROS: usize = 5;

#[derive(Debug, Default)]
pub struct Disco {
    /// Sons guardados na pasta dos dados: (nome, arquivo).
    pub sons: Vec<(String, PathBuf)>,
    pub inicia_windows: bool,
    pub instalado: bool,
    pub tam_banco: Option<u64>,
    /// None = ainda nao ha log.
    pub tam_log: Option<u64>,
    /// Erros mais recentes do log (o ultimo primeiro).
    pub erros: Vec<String>,
}

#[derive(Default)]
pub struct EstadoDisco {
    pub dados: Option<Disco>,
    aba: Option<Aba>,
    lido_em: Option<Instant>,
    lendo: bool,
}

impl EstadoDisco {
    /// Pede uma leitura nova no proximo quadro (algo acabou de mudar no disco).
    pub fn reler(&mut self) {
        self.lido_em = None;
    }

    pub fn chegou(&mut self, d: Disco) {
        self.lendo = false;
        self.dados = Some(d);
    }

    /// Hora de ler? So com uma aba que usa o disco, na tela.
    fn precisa(&mut self, aba: Aba, visivel: bool) -> bool {
        let usa = matches!(aba, Aba::Ajustes | Aba::Estatisticas | Aba::Sobre);
        if !usa || !visivel {
            // ao voltar, le de novo na hora
            self.aba = None;
            return false;
        }
        if self.aba != Some(aba) {
            self.aba = Some(aba);
            self.lido_em = None;
        }
        if self.lendo || self.lido_em.is_some_and(|t| t.elapsed() < RELER) {
            return false;
        }
        self.lendo = true;
        self.lido_em = Some(Instant::now());
        true
    }
}

fn erros_do_log(arq: &Path) -> Vec<String> {
    let Ok(b) = std::fs::read(arq) else {
        return Vec::new();
    };
    String::from_utf8_lossy(&b)
        .lines()
        .rev()
        .filter(|l| l.contains("[erro]"))
        .take(ERROS)
        .map(str::to_string)
        .collect()
}

fn ler(banco: &Path) -> Disco {
    let pasta = banco.parent().map(Path::to_path_buf).unwrap_or_default();
    let log = pasta.join(crate::registro::ARQUIVO);
    let tam = |a: &Path| std::fs::metadata(a).ok().map(|m| m.len());
    Disco {
        sons: crate::som::listar(&pasta.join(crate::som::PASTA)),
        inicia_windows: crate::sistema::inicia_com_windows(),
        instalado: crate::banco::instalado(),
        tam_banco: tam(banco),
        tam_log: tam(&log),
        erros: erros_do_log(&log),
    }
}

impl App {
    /// Chamado a cada quadro: le o disco numa thread quando a aba aberta precisa.
    pub(super) fn vigiar_disco(&mut self, ctx: &egui::Context) {
        if !self.disco.precisa(self.aba, self.visivel) {
            return;
        }
        ctx.request_repaint_after(RELER);
        let (tx, banco, ctx) = (self.tx.clone(), self.banco.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Disco(ler(&banco)));
            ctx.request_repaint();
        });
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_so_com_a_aba_na_tela() {
        let mut e = EstadoDisco::default();
        assert!(!e.precisa(Aba::Produtos, true), "aba que nao usa");
        assert!(!e.precisa(Aba::Ajustes, false), "minimizada");
        assert!(e.precisa(Aba::Ajustes, true), "abriu");
        assert!(!e.precisa(Aba::Ajustes, true), "ainda lendo");
        e.chegou(Disco::default());
        assert!(!e.precisa(Aba::Ajustes, true), "acabou de ler");
        assert!(e.precisa(Aba::Sobre, true), "trocou de aba");
        e.chegou(Disco::default());
        assert!(!e.precisa(Aba::Sobre, false), "minimizou");
        assert!(e.precisa(Aba::Sobre, true), "voltou");
        e.chegou(Disco::default());
        e.reler();
        assert!(e.precisa(Aba::Sobre, true), "algo mudou");
    }
}
