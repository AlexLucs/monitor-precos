//! A vitrine: um cartao por produto monitorado, com o menor preco de agora.

use std::collections::HashMap;

use dados::{Cartao, PontoSerie};
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Rect, Sense, Stroke, pos2, vec2};

use nucleo::valores::{contar, reais};

use super::modelo::{
    abaixo_do_alvo, acima_da_media, data_curta, desconto, menor_do_periodo, preco_antigo,
    texto_campanha, texto_lojas, texto_sem_preco, texto_unidade, variacao,
};
use super::pecas;
use super::tema::{LARANJA, Paleta, VERDE, negrito};

/// Menor largura de um cartao; as colunas esticam para ocupar a linha toda.
pub const LARGURA: f32 = 300.0;
pub const ALTURA: f32 = 145.0;
const FOLGA: f32 = 12.0;
const FOTO: f32 = 88.0;

/// Quantos cartoes por linha e a largura de cada um.
fn colunas(largura: f32) -> (usize, f32) {
    let n = (((largura + FOLGA) / (LARGURA + FOLGA)).floor() as usize).max(1);
    (n, (largura - (n - 1) as f32 * FOLGA) / n as f32)
}

/// Desenha a grade na `largura` dada; devolve o barcode do cartao clicado.
pub fn grade(
    ui: &mut egui::Ui,
    cartoes: &[&Cartao],
    p: &Paleta,
    fotos: &HashMap<String, String>,
    largura: f32,
) -> Option<String> {
    let mut clicado = None;
    let agora = super::modelo::agora_dias();
    let (n, largura_cartao) = colunas(largura);
    ui.spacing_mut().item_spacing = vec2(FOLGA, FOLGA);
    for linha in cartoes.chunks(n) {
        ui.horizontal(|ui| {
            for c in linha {
                if cartao(ui, c, p, largura_cartao, fotos.get(&c.barcode), agora) {
                    clicado = Some(c.barcode.clone());
                }
            }
        });
    }
    clicado
}

fn cartao(
    ui: &mut egui::Ui,
    c: &Cartao,
    p: &Paleta,
    largura: f32,
    foto_uri: Option<&String>,
    agora: f64,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(largura, ALTURA), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if !ui.is_rect_visible(rect) {
        return resp.clicked();
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &c.nome));
    let sem_estoque = c.menor.is_none();
    let pt = ui.painter_at(rect);
    let borda = if resp.hovered() || resp.has_focus() {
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

    let foto = Rect::from_min_size(dentro.min, vec2(FOTO, FOTO));
    let alfa = if sem_estoque { 110 } else { 255 };
    pecas::foto(ui, foto, foto_uri, &c.nome, alfa, p);
    selos(ui, &pt, c, foto.min - vec2(3.0, 3.0));
    if abaixo_do_alvo(c) {
        selo(
            &pt,
            pos2(foto.left() - 3.0, foto.bottom() - 17.0),
            "alvo",
            VERDE,
        );
    }

    // nome, preco e loja ao lado da foto
    let x = foto.right() + 12.0;
    let w = dentro.right() - x;
    let nome = pecas::cortado(ui, &c.nome, negrito(14.0), p.texto, w, 2);
    pt.galley(pos2(x, dentro.top()), nome, p.texto);
    let y = dentro.top() + 38.0;
    match c.menor {
        Some(m) => {
            let r = pecas::preco(&pt, pos2(x, y), m, 24.0, menor_do_periodo(c), p);
            pt.text(
                pos2(r.right() + 8.0, r.center().y),
                Align2::LEFT_CENTER,
                texto_unidade(c),
                FontId::proportional(12.0),
                p.fraco,
            );
        }
        None => {
            let g = pecas::cortado(ui, texto_sem_preco(c), negrito(14.0), p.fraco, w, 2);
            pt.galley(pos2(x, y), g, p.fraco);
        }
    }
    let y = foto.bottom() - 7.0;
    if let Some(camp) = c.campanhas.first() {
        let g = pecas::cortado(ui, &camp.titulo, negrito(12.0), PRETO, w - 12.0, 1);
        let r = Rect::from_center_size(
            pos2(x + g.size().x / 2.0 + 6.0, y),
            g.size() + vec2(12.0, 3.0),
        );
        pt.rect_filled(r, CornerRadius::same(4), LARANJA);
        pt.galley(r.min + vec2(6.0, 1.5), g, PRETO);
    } else {
        // preco sem confirmacao ha mais de um dia: a data vem antes da loja
        let antigo = preco_antigo(c, agora).map(|d| {
            let t = if sem_estoque {
                "checado em"
            } else {
                "preço de"
            };
            format!("{t} {d}")
        });
        let lojas = Some(texto_lojas(c)).filter(|t| !t.is_empty());
        let partes: Vec<String> = antigo.into_iter().chain(lojas).collect();
        let g = pecas::cortado(
            ui,
            &partes.join(" · "),
            FontId::proportional(12.0),
            p.fraco,
            w,
            1,
        );
        pt.galley(pos2(x, y - g.size().y / 2.0), g, p.fraco);
    }

    // rodape: minigrafico e variacao em 30 dias
    let (texto, cor) = match variacao(c) {
        Some(v) if v >= 0.5 => (format!("▲ {v:.0}%"), p.vermelho),
        Some(v) if v <= -0.5 => (format!("▼ {:.0}%", -v), p.verde),
        Some(_) => ("= estável".to_string(), p.fraco),
        None => (String::new(), p.fraco),
    };
    let graf = Rect::from_min_max(
        pos2(dentro.left(), dentro.bottom() - 26.0),
        pos2(dentro.right() - 80.0, dentro.bottom()),
    );
    degraus(&pt, graf, &c.serie, p.preco);
    pt.text(
        pos2(dentro.right(), graf.center().y),
        Align2::RIGHT_CENTER,
        texto,
        negrito(13.0),
        cor,
    );
    let clicou = resp.clicked();
    resp.on_hover_ui(|ui| dica(ui, c));
    clicou
}

/// Texto do cartao: escuro sobre o laranja da campanha.
const PRETO: Color32 = Color32::from_rgb(0x1A, 0x0A, 0x00);

/// Ao passar o mouse: lojas com o menor preco, campanhas e quando foi checado.
fn dica(ui: &mut egui::Ui, c: &Cartao) {
    if !c.lojas.is_empty() {
        ui.label(c.lojas.join("\n"));
    }
    for x in &c.campanhas {
        ui.label(format!("campanha: {}", texto_campanha(x)));
    }
    if let Some(a) = c.alvo.filter(|_| abaixo_do_alvo(c)) {
        ui.label(format!("abaixo do alvo de R$ {}", reais(a)));
    }
    if c.sem_resposta > 0 {
        ui.label(format!(
            "{} sem resposta: o menor preço pode ser outro",
            contar(c.sem_resposta, "loja", "lojas")
        ));
    }
    ui.label(match c.quando.as_deref() {
        Some(q) => format!("checado em {}", data_curta(q)),
        None => "nunca checado".into(),
    });
}

/// Selo curto no canto da foto; o texto completo fica na dica.
fn selos(ui: &egui::Ui, pt: &egui::Painter, c: &Cartao, canto: egui::Pos2) {
    if c.menor.is_none() {
        if c.quando.is_some() && c.sem_resposta == 0 {
            let t = if c.sem_produto {
                "sem o produto"
            } else {
                "sem estoque"
            };
            selo(pt, canto, t, CINZA_SELO);
        }
        return;
    }
    let (texto, cor, dica) = if let Some(d) = desconto(c) {
        (
            format!("−{d}%"),
            VERDE,
            format!("{d}% abaixo da média dos últimos 30 dias"),
        )
    } else if let Some(d) = acima_da_media(c) {
        (
            format!("+{d}%"),
            CINZA_SELO,
            format!("{d}% acima da média dos últimos 30 dias"),
        )
    } else {
        return;
    };
    let r = selo(pt, canto, &texto, cor);
    ui.interact(r, ui.scope_id().with(("selo", &c.barcode)), Sense::hover())
        .on_hover_text(dica);
}

/// Cinza dos selos neutros (acima da media, sem estoque).
const CINZA_SELO: Color32 = Color32::from_rgb(0x5B, 0x67, 0x85);

/// Desenha o selo e devolve o retangulo ocupado.
fn selo(pt: &egui::Painter, canto: egui::Pos2, texto: &str, cor: Color32) -> Rect {
    let g = pt.layout_no_wrap(texto.to_string(), negrito(12.0), Color32::WHITE);
    let r = Rect::from_min_size(canto, g.size() + vec2(12.0, 4.0));
    pt.rect_filled(r, CornerRadius::same(4), cor);
    pt.galley(canto + vec2(6.0, 2.0), g, Color32::WHITE);
    r
}

/// Minigrafico em degraus; pontos sem preco viram lacuna. O preco de
/// agora leva um ponto no fim da linha.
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
    let r = Rect::from_min_max(r.min, pos2(r.right() - 4.0, r.bottom()));
    let px = |x: f64| r.left() + ((x - x0) / dx) as f32 * r.width();
    let py = |v: i64| {
        if max == min {
            r.center().y
        } else {
            r.bottom() - 4.0 - (v - min) as f32 / dy * (r.height() - 8.0)
        }
    };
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
    if let Some((_, Some(v))) = pts.last() {
        pt.circle_filled(pos2(r.right(), py(*v)), 3.5, cor);
    }
    if trecho.len() == 1 {
        trecho.push(pos2(r.right(), trecho[0].y));
    }
    fechar(&mut trecho);
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn cartoes_ocupam_a_linha_toda() {
        for (largura, n) in [(1024.0, 3), (712.0, 2), (412.0, 1), (1640.0, 5), (250.0, 1)] {
            let (k, w) = colunas(largura);
            assert_eq!(k, n, "largura {largura}");
            assert!((w * k as f32 + FOLGA * (k as f32 - 1.0) - largura).abs() < 0.5);
        }
    }
}
