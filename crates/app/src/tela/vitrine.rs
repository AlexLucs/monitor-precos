//! A vitrine: um cartao por produto monitorado, com o menor preco de agora.

use dados::{Cartao, PontoSerie};
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Rect, Sense, Stroke, pos2, vec2};
use nucleo::valores::reais;

use super::modelo::{acima_da_media, data_curta, desconto, texto_lojas, texto_unidade, variacao};
use super::tema::{LARANJA, Paleta, VERDE, VERMELHO, negrito};

pub const LARGURA: f32 = 228.0;
pub const ALTURA: f32 = 318.0;
const FOLGA: f32 = 14.0;

/// Desenha a grade; devolve o barcode do cartao clicado.
pub fn grade(
    ui: &mut egui::Ui,
    cartoes: &[&Cartao],
    p: &Paleta,
    fotos: &std::collections::HashMap<String, String>,
) -> Option<String> {
    let mut clicado = None;
    let largura = ui.available_width();
    let colunas = (((largura + FOLGA) / (LARGURA + FOLGA)).floor() as usize).max(1);
    let sobra = largura - colunas as f32 * LARGURA - (colunas - 1) as f32 * FOLGA;
    let largura_cartao = LARGURA + (sobra / colunas as f32).clamp(0.0, 60.0);
    for linha in cartoes.chunks(colunas) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = FOLGA;
            for c in linha {
                if cartao(ui, c, p, largura_cartao, fotos.get(&c.barcode)) {
                    clicado = Some(c.barcode.clone());
                }
            }
        });
        ui.add_space(FOLGA - ui.spacing().item_spacing.y);
    }
    clicado
}

fn cartao(
    ui: &mut egui::Ui,
    c: &Cartao,
    p: &Paleta,
    largura: f32,
    foto_uri: Option<&String>,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(largura, ALTURA), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if !ui.is_rect_visible(rect) {
        return resp.clicked();
    }
    let sem_estoque = c.menor.is_none();
    let pt = ui.painter_at(rect);
    let borda = if resp.hovered() {
        Stroke::new(1.5, p.preco)
    } else {
        Stroke::new(1.0, p.borda)
    };
    pt.rect(
        rect,
        CornerRadius::same(10),
        p.cartao,
        borda,
        egui::StrokeKind::Inside,
    );
    let dentro = rect.shrink(12.0);
    let mut y = dentro.top();

    // foto
    let foto = Rect::from_min_size(pos2(dentro.left(), y), vec2(dentro.width(), 116.0));
    // com foto, o fundo e sempre branco: fotos com fundo branco e transparentes ficam
    // iguais (o branco ocupa o retangulo todo), no tema claro e no escuro
    let fundo = if foto_uri.is_some() {
        Color32::WHITE
    } else {
        p.foto
    };
    pt.rect_filled(foto, CornerRadius::same(8), fundo);
    if let Some(uri) = foto_uri {
        let img = egui::Image::new(uri.clone())
            .fit_to_exact_size(foto.shrink(6.0).size())
            .maintain_aspect_ratio(true);
        let tint = if sem_estoque {
            Color32::from_white_alpha(110)
        } else {
            Color32::WHITE
        };
        // mantem a proporcao da foto: o retangulo segue o tamanho calculado
        let caixa = foto.shrink(6.0).size();
        let tamanho = img.load_and_calc_size(ui, caixa).unwrap_or(caixa);
        img.tint(tint)
            .paint_at(ui, Rect::from_center_size(foto.center(), tamanho));
    } else {
        pt.text(
            foto.center(),
            Align2::CENTER_CENTER,
            if c.foto.is_some() {
                "carregando foto…"
            } else {
                "sem foto"
            },
            FontId::proportional(12.0),
            p.fraco,
        );
    }
    // selo curto no canto (cobre pouco a foto); o texto completo fica na dica
    let canto = pos2(foto.left() + 6.0, foto.top() + 6.0);
    let media = if sem_estoque {
        None
    } else if let Some(d) = desconto(c) {
        Some((
            format!("−{d}%"),
            VERDE,
            format!("{d}% abaixo da média dos últimos 30 dias"),
        ))
    } else {
        acima_da_media(c).map(|d| {
            (
                format!("+{d}%"),
                CINZA_SELO,
                format!("{d}% acima da média dos últimos 30 dias"),
            )
        })
    };
    if let Some((texto, cor, dica)) = media {
        let r = selo(&pt, canto, &texto, cor);
        ui.interact(r, ui.scope_id().with(("selo", &c.barcode)), Sense::hover())
            .on_hover_text(dica);
    }
    if sem_estoque {
        selo(&pt, canto, "sem estoque", CINZA_SELO);
    }
    y = foto.bottom();
    if let Some(camp) = c.campanhas.first() {
        let faixa = Rect::from_min_size(pos2(foto.left(), y - 2.0), vec2(foto.width(), 20.0));
        pt.rect_filled(
            faixa,
            CornerRadius {
                nw: 0,
                ne: 0,
                sw: 6,
                se: 6,
            },
            LARANJA,
        );
        pt.text(
            faixa.center(),
            Align2::CENTER_CENTER,
            cortar(camp, 34),
            negrito(11.0),
            Color32::WHITE,
        );
        y = faixa.bottom();
    }
    y += 8.0;

    // nome, "de" riscado, preco
    let nome = pt.layout(c.nome.clone(), negrito(14.0), p.texto, dentro.width());
    let nome_h = nome.size().y.min(38.0);
    pt.with_clip_rect(Rect::from_min_size(
        pos2(dentro.left(), y),
        vec2(dentro.width(), nome_h),
    ))
    .galley(pos2(dentro.left(), y), nome, p.texto);
    y += nome_h + 4.0;
    if let Some(de) = c.de.filter(|de| c.menor.is_some_and(|m| *de > m)) {
        let r = pt.text(
            pos2(dentro.left(), y),
            Align2::LEFT_TOP,
            format!("R$ {}", reais(de)),
            FontId::proportional(12.0),
            p.fraco,
        );
        pt.line_segment(
            [pos2(r.left(), r.center().y), pos2(r.right(), r.center().y)],
            Stroke::new(1.0, p.fraco),
        );
    }
    y += 16.0;
    match c.menor {
        Some(m) => {
            let r = pt.text(
                pos2(dentro.left(), y),
                Align2::LEFT_TOP,
                format!("R$ {}", reais(m)),
                negrito(22.0),
                p.preco,
            );
            pt.text(
                pos2(r.right() + 6.0, r.bottom() - 4.0),
                Align2::LEFT_BOTTOM,
                texto_unidade(c),
                FontId::proportional(12.0),
                p.fraco,
            );
        }
        None => {
            pt.text(
                pos2(dentro.left(), y + 4.0),
                Align2::LEFT_TOP,
                "Sem estoque nas lojas",
                negrito(15.0),
                p.fraco,
            );
        }
    }
    y += 30.0;
    pt.text(
        pos2(dentro.left(), y),
        Align2::LEFT_TOP,
        cortar(&texto_lojas(c), 32),
        FontId::proportional(12.0),
        p.fraco,
    );

    // rodape: minigrafico, variacao e hora da checagem
    let base = dentro.bottom();
    let graf = Rect::from_min_max(
        pos2(dentro.left(), base - 46.0),
        pos2(dentro.left() + 110.0, base - 16.0),
    );
    degraus(&pt, graf, &c.serie, p.preco);
    pt.text(
        pos2(dentro.left(), base),
        Align2::LEFT_BOTTOM,
        c.quando
            .as_deref()
            .map(data_curta)
            .unwrap_or("nunca checado".into()),
        FontId::proportional(11.0),
        p.fraco,
    );
    let (texto, cor) = match variacao(c) {
        Some(v) if v >= 0.5 => (format!("▲ {v:.0}%"), VERMELHO),
        Some(v) if v <= -0.5 => (format!("▼ {:.0}%", -v), VERDE),
        Some(_) => ("= estável".to_string(), p.fraco),
        None => (String::new(), p.fraco),
    };
    pt.text(
        pos2(dentro.right(), base - 30.0),
        Align2::RIGHT_CENTER,
        texto,
        negrito(12.0),
        cor,
    );
    if !texto_lojas(c).is_empty() {
        resp.clone().on_hover_text(c.lojas.join("\n"));
    }
    resp.clicked()
}

/// Cinza dos selos neutros (acima da media, sem estoque).
const CINZA_SELO: Color32 = Color32::from_rgb(0x6A, 0x72, 0x82);

/// Desenha o selo e devolve o retangulo ocupado.
fn selo(pt: &egui::Painter, canto: egui::Pos2, texto: &str, cor: Color32) -> Rect {
    let g = pt.layout_no_wrap(texto.to_string(), negrito(11.0), Color32::WHITE);
    let r = Rect::from_min_size(canto, g.size() + vec2(12.0, 4.0));
    pt.rect_filled(r, CornerRadius::same(4), cor);
    pt.galley(canto + vec2(6.0, 2.0), g, Color32::WHITE);
    r
}

/// Minigrafico em degraus; pontos sem preco viram lacuna.
pub fn degraus(pt: &egui::Painter, r: Rect, serie: &[PontoSerie], cor: Color32) {
    let pts: Vec<(f64, Option<i64>)> = serie
        .iter()
        .filter_map(|p| super::modelo::dias(&p.quando).map(|x| (x, p.menor)))
        .collect();
    let valores: Vec<i64> = pts.iter().filter_map(|p| p.1).collect();
    let (Some(min), Some(max)) = (valores.iter().min(), valores.iter().max()) else {
        return;
    };
    let (x0, x1) = (pts[0].0, pts[pts.len() - 1].0);
    let dx = (x1 - x0).max(1e-9);
    let dy = (max - min).max(1) as f32;
    let px = |x: f64| r.left() + ((x - x0) / dx) as f32 * r.width();
    let py = |v: i64| r.bottom() - 2.0 - (v - min) as f32 / dy * (r.height() - 4.0);
    let mut trecho: Vec<egui::Pos2> = Vec::new();
    let fechar = |t: &mut Vec<egui::Pos2>| {
        if t.len() >= 2 {
            pt.add(egui::Shape::line(std::mem::take(t), Stroke::new(2.0, cor)));
        } else {
            t.clear();
        }
    };
    for (i, (x, v)) in pts.iter().enumerate() {
        match v {
            Some(v) => {
                let y = py(*v);
                if let Some(ult) = trecho.last().copied() {
                    trecho.push(pos2(px(*x), ult.y));
                }
                trecho.push(pos2(px(*x), y));
                if i == pts.len() - 1 {
                    trecho.push(pos2(r.right(), y));
                }
            }
            None => fechar(&mut trecho),
        }
    }
    if trecho.len() == 1 {
        trecho.push(pos2(r.right(), trecho[0].y));
    }
    fechar(&mut trecho);
}

fn cortar(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(n - 1).collect::<String>())
    }
}
