//! Cores e fontes com base no site do Mateus Mais (azul, Work Sans, selo verde, faixa laranja).

use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, Visuals};

pub const AZUL: Color32 = Color32::from_rgb(0x14, 0x47, 0xE6);
pub const AZUL_ESCURO: Color32 = Color32::from_rgb(0x19, 0x3C, 0xB8);
pub const VERDE: Color32 = Color32::from_rgb(0x00, 0xA6, 0x3E);
pub const LARANJA: Color32 = Color32::from_rgb(0xFF, 0x5A, 0x1F);
pub const VERMELHO: Color32 = Color32::from_rgb(0xE7, 0x00, 0x0B);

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
    pub foto: Color32,
    pub preco: Color32,
}

pub fn paleta(ctx: &egui::Context) -> Paleta {
    if ctx.theme() == egui::Theme::Dark {
        Paleta {
            fundo: Color32::from_rgb(0x0F, 0x17, 0x2B),
            cartao: Color32::from_rgb(0x1D, 0x29, 0x3D),
            borda: Color32::from_rgb(0x33, 0x41, 0x55),
            texto: Color32::from_rgb(0xE5, 0xE7, 0xEB),
            fraco: Color32::from_rgb(0xB8, 0xC0, 0xCC),
            foto: Color32::from_rgb(0x26, 0x33, 0x4A),
            preco: Color32::from_rgb(0x7A, 0x9C, 0xFF),
        }
    } else {
        Paleta {
            fundo: Color32::from_rgb(0xF3, 0xF4, 0xF6),
            cartao: Color32::WHITE,
            borda: Color32::from_rgb(0xE5, 0xE7, 0xEB),
            texto: Color32::from_rgb(0x1D, 0x29, 0x3D),
            fraco: Color32::from_rgb(0x4B, 0x55, 0x63),
            // fotos tem fundo branco: a moldura branca evita a caixa cinza em volta
            foto: Color32::WHITE,
            preco: AZUL,
        }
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

    for (tema, mut v) in [
        (egui::Theme::Light, Visuals::light()),
        (egui::Theme::Dark, Visuals::dark()),
    ] {
        v.selection.bg_fill = AZUL;
        v.selection.stroke = egui::Stroke::new(1.0, Color32::WHITE);
        v.hyperlink_color = AZUL;
        // texto dos widgets com mais contraste que o padrao do egui
        let texto = if tema == egui::Theme::Light {
            Color32::from_rgb(0x1D, 0x29, 0x3D)
        } else {
            Color32::from_rgb(0xE5, 0xE7, 0xEB)
        };
        v.widgets.noninteractive.fg_stroke.color = texto;
        v.widgets.inactive.fg_stroke.color = texto;
        v.panel_fill = if tema == egui::Theme::Light {
            Color32::from_rgb(0xF3, 0xF4, 0xF6)
        } else {
            Color32::from_rgb(0x0F, 0x17, 0x2B)
        };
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
