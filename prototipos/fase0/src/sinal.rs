//! Pedidos que chegam de fora da janela (bandeja, aviso clicado, segunda instancia)
//! e o "acordar" da janela, que funciona mesmo com ela escondida.

use std::sync::{Mutex, OnceLock};

use eframe::egui;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tela {
    Grafico,
    Testes,
    Ajustes,
    Registro,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pedido {
    /// Mostrar a janela, opcionalmente numa tela especifica.
    Mostrar(Option<Tela>),
    AvisoTeste,
    Sair,
}

static FILA: Mutex<Vec<Pedido>> = Mutex::new(Vec::new());
static CONTEXTO: OnceLock<egui::Context> = OnceLock::new();

pub fn guardar_contexto(ctx: &egui::Context) {
    let _ = CONTEXTO.set(ctx.clone());
}

/// Coloca o pedido na fila e acorda a janela.
/// Para "Mostrar", tambem mostra a janela direto pelo sistema, sem esperar o desenho.
pub fn pedir(p: Pedido) {
    if let Ok(mut f) = FILA.lock() {
        f.push(p);
    }
    if let Pedido::Mostrar(_) = p {
        crate::plataforma::mostrar_janela_nativa();
    }
    acordar();
}

pub fn acordar() {
    if let Some(ctx) = CONTEXTO.get() {
        ctx.request_repaint();
    }
}

pub fn retirar() -> Vec<Pedido> {
    FILA.lock()
        .map(|mut f| std::mem::take(&mut *f))
        .unwrap_or_default()
}
