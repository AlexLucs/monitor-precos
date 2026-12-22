//! Campos de texto: colar com limpeza e menu do botao direito (recortar, copiar, colar).

use eframe::egui::{self, text::CCursor, text::CCursorRange};

use super::formulario::{LIMITE_CAMPO, limpar_colado};

/// Limpa todo texto colado neste quadro (Ctrl+V, Shift+Insert) antes de chegar ao campo.
pub fn limpar_colagens(ctx: &egui::Context) {
    ctx.input_mut(|i| {
        for e in &mut i.events {
            if let egui::Event::Paste(t) = e {
                *t = limpar_colado(t);
            }
        }
    });
}

/// Indices (em caracteres) do trecho selecionado; sem selecao, (cursor, cursor).
fn selecao(ctx: &egui::Context, id: egui::Id, texto: &str) -> (usize, usize) {
    let n = texto.chars().count();
    egui::text_edit::TextEditState::load(ctx, id)
        .and_then(|s| s.cursor.char_range())
        .map(|r| {
            let (a, b) = (r.primary.index.0.min(n), r.secondary.index.0.min(n));
            (a.min(b), a.max(b))
        })
        .unwrap_or((n, n))
}

/// Byte do caractere `i` (ou o fim).
fn byte(texto: &str, i: usize) -> usize {
    texto.char_indices().nth(i).map_or(texto.len(), |(b, _)| b)
}

/// Troca o trecho [a, b) por `novo`, respeitando `limite`; devolve onde fica o cursor.
pub fn trocar(texto: &mut String, a: usize, b: usize, novo: &str, limite: usize) -> usize {
    let resto = texto.chars().count() - (b - a);
    let cabe = limite.saturating_sub(resto);
    let novo: String = novo.chars().take(cabe).collect();
    let (ba, bb) = (byte(texto, a), byte(texto, b));
    texto.replace_range(ba..bb, &novo);
    a + novo.chars().count()
}

fn por_cursor(ctx: &egui::Context, id: egui::Id, i: usize) {
    if let Some(mut s) = egui::text_edit::TextEditState::load(ctx, id) {
        s.cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(i))));
        s.store(ctx, id);
    }
}

/// Campo de uma linha com limite de tamanho e menu do botao direito.
pub fn linha(ui: &mut egui::Ui, texto: &mut String, dica: &str, largura: f32) -> egui::Response {
    let r = ui.add(
        egui::TextEdit::singleline(texto)
            .hint_text(dica)
            .char_limit(LIMITE_CAMPO)
            .desired_width(largura),
    );
    menu(&r, texto, LIMITE_CAMPO);
    r
}

/// Menu do botao direito de um campo de texto.
pub fn menu(r: &egui::Response, texto: &mut String, limite: usize) {
    let (ctx, id) = (r.ctx.clone(), r.id);
    r.context_menu(|ui| {
        let (a, b) = selecao(&ctx, id, texto);
        let trecho: String = texto.chars().skip(a).take(b - a).collect();
        if ui
            .add_enabled(a < b, egui::Button::new("Recortar"))
            .clicked()
        {
            ctx.copy_text(trecho.clone());
            let c = trocar(texto, a, b, "", limite);
            por_cursor(&ctx, id, c);
            ui.close();
        }
        if ui.add_enabled(a < b, egui::Button::new("Copiar")).clicked() {
            ctx.copy_text(trecho);
            ui.close();
        }
        if ui.button("Colar").clicked() {
            let colado = arboard::Clipboard::new()
                .and_then(|mut c| c.get_text())
                .map(|t| limpar_colado(&t))
                .unwrap_or_default();
            if !colado.is_empty() {
                let c = trocar(texto, a, b, &colado, limite);
                por_cursor(&ctx, id, c);
            }
            ui.close();
        }
        ui.separator();
        if ui
            .add_enabled(!texto.is_empty(), egui::Button::new("Limpar"))
            .clicked()
        {
            texto.clear();
            ui.close();
        }
    });
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn troca_respeita_limite_e_acentos() {
        let mut t = "café leite".to_string();
        assert_eq!(trocar(&mut t, 5, 10, "pão", 200), 8);
        assert_eq!(t, "café pão");
        let mut t = "1234".to_string();
        assert_eq!(trocar(&mut t, 4, 4, "56789", 6), 6);
        assert_eq!(t, "123456");
        let mut t = "abc".to_string();
        trocar(&mut t, 0, 3, "", 10);
        assert!(t.is_empty());
    }
}
