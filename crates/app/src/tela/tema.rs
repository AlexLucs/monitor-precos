//! Cores e fontes com base no site do Mateus Mais (azul, Work Sans, selo verde, faixa laranja).

use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, Visuals};

pub const AZUL: Color32 = Color32::from_rgb(0x14, 0x47, 0xE6);
pub const VERDE: Color32 = Color32::from_rgb(0x00, 0x7A, 0x2F);
pub const LARANJA: Color32 = Color32::from_rgb(0xFF, 0x5A, 0x1F);
pub const VERMELHO: Color32 = Color32::from_rgb(0xC1, 0x00, 0x07);
/// Etiqueta de preco de gondola: o menor preco dos ultimos 30 dias.
pub const AMARELO: Color32 = Color32::from_rgb(0xFF, 0xD9, 0x1A);
pub const ETIQUETA_TEXTO: Color32 = Color32::from_rgb(0x0B, 0x1E, 0x5B);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tema {
    Claro,
    Escuro,
    Automatico,
}

impl Tema {
    pub const TODOS: [Tema; 3] = [Tema::Claro, Tema::Escuro, Tema::Automatico];
    pub fn texto(self) -> &'static str {
        match self {
            Tema::Claro => "Claro",
            Tema::Escuro => "Escuro",
            Tema::Automatico => "Automático",
        }
    }
    pub fn aplicar(self, ctx: &egui::Context) {
        ctx.set_theme(match self {
            Tema::Claro => egui::ThemePreference::Light,
            Tema::Escuro => egui::ThemePreference::Dark,
            Tema::Automatico => egui::ThemePreference::System,
        });
    }
}

/// Cores que dependem do tema.
#[derive(Debug, Clone, Copy)]
pub struct Paleta {
    pub fundo: Color32,
    pub cartao: Color32,
    pub borda: Color32,
    pub texto: Color32,
    pub fraco: Color32,
    pub preco: Color32,
    /// Queda e alta em texto (com contraste nos dois temas).
    pub verde: Color32,
    pub vermelho: Color32,
    /// Fundo discreto: opcoes, linha escolhida, foto que falta.
    pub suave: Color32,
    /// Menu lateral e o item aberto nele.
    pub menu: Color32,
    pub menu_aberto: Color32,
    pub campo: Color32,
    /// Contorno de botoes, campos e caixas de marcar.
    pub contorno: Color32,
}

const fn cor(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

const CLARA: Paleta = Paleta {
    fundo: cor(0xEFF3FC),
    cartao: Color32::WHITE,
    borda: cor(0xD5DEF2),
    texto: cor(0x101B3B),
    fraco: cor(0x4E5B7C),
    preco: AZUL,
    verde: cor(0x00752C),
    vermelho: VERMELHO,
    suave: cor(0xE1E9FB),
    menu: AZUL,
    menu_aberto: cor(0x0E37BD),
    campo: Color32::WHITE,
    contorno: cor(0xB4C1E0),
};

const ESCURA: Paleta = Paleta {
    fundo: cor(0x0A1230),
    cartao: cor(0x142048),
    borda: cor(0x2A3868),
    texto: cor(0xE9EEFC),
    fraco: cor(0xAAB7D9),
    preco: cor(0x9DB8FF),
    verde: cor(0x4ADE80),
    vermelho: cor(0xFF8A8A),
    suave: cor(0x22315F),
    menu: cor(0x0F1F66),
    menu_aberto: cor(0x1D3490),
    campo: cor(0x0F1A3E),
    contorno: cor(0x4A5B96),
};

pub fn paleta(ctx: &egui::Context) -> Paleta {
    if ctx.theme() == egui::Theme::Dark {
        ESCURA
    } else {
        CLARA
    }
}

/// Cor da chave ligada.
pub fn ligado(ctx: &egui::Context) -> Color32 {
    if ctx.theme() == egui::Theme::Dark {
        cor(0x4C74FF)
    } else {
        AZUL
    }
}

pub const NEGRITO: &str = "work-sans-bold";

pub fn instalar(ctx: &egui::Context) {
    let mut f = FontDefinitions::default();
    f.font_data.insert(
        "work-sans".into(),
        FontData::from_static(include_bytes!("../../fontes/WorkSans-Regular.ttf")).into(),
    );
    f.font_data.insert(
        NEGRITO.into(),
        FontData::from_static(include_bytes!("../../fontes/WorkSans-Bold.ttf")).into(),
    );
    if let Some(l) = f.families.get_mut(&FontFamily::Proportional) {
        l.insert(0, "work-sans".into());
    }
    // negrito com os simbolos das fontes padrao como reserva
    let mut negrito = vec![NEGRITO.to_string()];
    negrito.extend(
        f.families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default(),
    );
    f.families.insert(FontFamily::Name(NEGRITO.into()), negrito);
    ctx.set_fonts(f);

    for (tema, mut v, p) in [
        (egui::Theme::Light, Visuals::light(), CLARA),
        (egui::Theme::Dark, Visuals::dark(), ESCURA),
    ] {
        use egui::Stroke;
        v.selection.bg_fill = AZUL;
        v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        v.hyperlink_color = p.preco;
        v.panel_fill = p.fundo;
        v.window_fill = p.cartao;
        v.window_stroke = Stroke::new(1.0, p.borda);
        v.extreme_bg_color = p.campo;
        v.faint_bg_color = p.fundo.gamma_multiply(0.6);
        v.weak_text_color = Some(p.fraco);
        // trilho do volume cheio ate o ponto escolhido
        v.slider_trailing_fill = true;
        v.handle_shape = egui::style::HandleShape::Circle;
        let w = &mut v.widgets;
        w.noninteractive.fg_stroke.color = p.texto;
        w.noninteractive.bg_stroke = Stroke::new(1.0, p.borda);
        // botoes, campos e caixas: fundo do cartao com borda visivel
        for (x, fundo, borda) in [
            (&mut w.inactive, p.cartao, p.contorno),
            (&mut w.hovered, p.suave, p.preco),
            (&mut w.active, p.suave, p.preco),
            (&mut w.open, p.suave, p.preco),
        ] {
            x.weak_bg_fill = fundo;
            x.bg_fill = fundo;
            x.bg_stroke = Stroke::new(1.0, borda);
            x.fg_stroke = Stroke::new(1.5, p.texto);
            x.corner_radius = egui::CornerRadius::same(6);
        }
        // caixa de marcar e trilho do volume se destacam do cartao
        w.inactive.bg_fill = p.suave;
        ctx.set_visuals_of(tema, v);
    }
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(12.0, 5.0);
        // altura unica para botoes, campos e combos: linhas de grade alinhadas
        s.spacing.interact_size.y = 30.0;
        // letras um pouco maiores que o padrao (12,5 -> 14,5)
        use egui::{FontId, TextStyle};
        s.text_styles = [
            (TextStyle::Small, FontId::proportional(12.5)),
            (TextStyle::Body, FontId::proportional(14.5)),
            (TextStyle::Button, FontId::proportional(14.5)),
            (TextStyle::Heading, FontId::proportional(20.0)),
            (TextStyle::Monospace, FontId::monospace(13.5)),
        ]
        .into();
    });
}

pub fn negrito(tamanho: f32) -> egui::FontId {
    egui::FontId::new(tamanho, FontFamily::Name(NEGRITO.into()))
}

#[cfg(test)]
mod testes_fontes {
    use super::*;

    #[test]
    fn simbolos_da_tela_tem_fonte() {
        let ctx = egui::Context::default();
        instalar(&ctx);
        let mut saida = ctx.run_ui(Default::default(), |_| {});
        saida.textures_delta.clear();
        for familia in [FontFamily::Proportional, FontFamily::Name(NEGRITO.into())] {
            let id = egui::FontId::new(13.0, familia);
            for ch in "✔★⚠▼▲▶×—…→−·".chars() {
                assert!(
                    ctx.fonts_mut(|f| f.has_glyph(&id, ch)),
                    "{ch} sem fonte em {id:?}"
                );
            }
        }
    }
}
