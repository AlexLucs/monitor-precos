//! Pecas visuais comuns das telas: icones, etiqueta de preco, foto, chave liga/desliga,
//! botoes de escolha, titulo da tela e linhas de ajuste. Tudo desenhado pelo app.

use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontId, Galley, Pos2, Rect, Response, RichText, Sense, Shape,
    Stroke, Vec2, pos2, vec2,
};
use nucleo::valores::reais;

use super::tema::{AMARELO, AZUL, ETIQUETA_TEXTO, Paleta, VERMELHO, negrito};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icone {
    Produtos,
    Historico,
    Comparar,
    Avisos,
    Cadastro,
    Lojas,
    Estatisticas,
    Ajustes,
    Sobre,
    Editar,
    Remover,
    Lupa,
    Sol,
    Lua,
    Subir,
    Descer,
    Checar,
}

/// Desenha o icone (traco) dentro do quadrado `r`; as contas usam uma malha de 20x20.
pub fn icone(pt: &egui::Painter, r: Rect, qual: Icone, cor: Color32) {
    let e = r.width() / 20.0;
    let s = Stroke::new((1.8 * e).max(1.2), cor);
    let q = |x: f32, y: f32| r.min + vec2(x, y) * e;
    let l = |pts: &[(f32, f32)]| {
        pt.add(Shape::line(pts.iter().map(|(x, y)| q(*x, *y)).collect(), s));
    };
    let c = |x: f32, y: f32, raio: f32| {
        pt.circle_stroke(q(x, y), raio * e, s);
    };
    let arco = |x: f32, y: f32, raio: f32, de: f32, ate: f32| -> Vec<(f32, f32)> {
        (0..=16)
            .map(|i| {
                let a = (de + (ate - de) * i as f32 / 16.0).to_radians();
                (x + raio * a.cos(), y + raio * a.sin())
            })
            .collect()
    };
    match qual {
        Icone::Produtos => {
            for (x, y) in [(3.0, 3.0), (11.5, 3.0), (3.0, 11.5), (11.5, 11.5)] {
                pt.rect_stroke(
                    Rect::from_min_size(q(x, y), Vec2::splat(5.5 * e)),
                    1.0,
                    s,
                    egui::StrokeKind::Middle,
                );
            }
        }
        Icone::Historico => l(&[
            (3.0, 5.0),
            (8.0, 5.0),
            (8.0, 11.0),
            (13.0, 11.0),
            (13.0, 15.0),
            (17.0, 15.0),
        ]),
        Icone::Comparar => {
            l(&[(3.0, 15.0), (8.0, 15.0), (8.0, 8.0), (17.0, 8.0)]);
            l(&[(3.0, 5.0), (12.0, 5.0), (12.0, 13.0), (17.0, 13.0)]);
        }
        Icone::Avisos => {
            let mut v = vec![(3.5, 15.0), (5.0, 13.5)];
            v.extend(arco(10.0, 8.5, 5.0, 180.0, 360.0));
            v.extend([(15.0, 13.5), (16.5, 15.0), (3.5, 15.0)]);
            l(&v);
            l(&[(8.5, 18.0), (11.5, 18.0)]);
        }
        Icone::Cadastro => {
            l(&[(3.0, 5.0), (17.0, 5.0)]);
            l(&[(3.0, 10.0), (11.0, 10.0)]);
            l(&[(3.0, 15.0), (10.0, 15.0)]);
            l(&[(14.5, 10.0), (14.5, 17.0)]);
            l(&[(11.0, 13.5), (18.0, 13.5)]);
        }
        Icone::Lojas => {
            l(&[(3.0, 8.0), (4.5, 4.0), (15.5, 4.0), (17.0, 8.0), (3.0, 8.0)]);
            l(&[(4.0, 8.0), (4.0, 17.0), (16.0, 17.0), (16.0, 8.0)]);
            l(&[(8.0, 17.0), (8.0, 12.0), (12.0, 12.0), (12.0, 17.0)]);
        }
        Icone::Estatisticas => {
            l(&[(4.0, 17.0), (4.0, 11.0)]);
            l(&[(10.0, 17.0), (10.0, 4.0)]);
            l(&[(16.0, 17.0), (16.0, 8.0)]);
        }
        Icone::Ajustes => {
            l(&[(3.0, 6.0), (10.0, 6.0)]);
            l(&[(14.0, 6.0), (17.0, 6.0)]);
            l(&[(3.0, 14.0), (6.0, 14.0)]);
            l(&[(10.0, 14.0), (17.0, 14.0)]);
            c(12.0, 6.0, 2.0);
            c(8.0, 14.0, 2.0);
        }
        Icone::Sobre => {
            c(10.0, 10.0, 7.0);
            l(&[(10.0, 9.5), (10.0, 14.0)]);
            pt.circle_filled(q(10.0, 6.5), 1.1 * e, cor);
        }
        Icone::Editar => l(&[
            (4.0, 16.0),
            (5.0, 12.0),
            (13.0, 4.0),
            (16.0, 7.0),
            (8.0, 15.0),
            (4.0, 16.0),
        ]),
        Icone::Remover => {
            l(&[(4.0, 6.0), (16.0, 6.0)]);
            l(&[(8.0, 6.0), (8.0, 3.5), (12.0, 3.5), (12.0, 6.0)]);
            l(&[(5.5, 6.0), (6.5, 17.0), (13.5, 17.0), (14.5, 6.0)]);
        }
        Icone::Lupa => {
            c(9.0, 9.0, 5.0);
            l(&[(13.0, 13.0), (17.0, 17.0)]);
        }
        Icone::Sol => {
            c(10.0, 10.0, 3.5);
            for g in 0..8 {
                let a = (g as f32 * 45.0).to_radians();
                let (x, y) = (a.cos(), a.sin());
                l(&[
                    (10.0 + 6.0 * x, 10.0 + 6.0 * y),
                    (10.0 + 8.0 * x, 10.0 + 8.0 * y),
                ]);
            }
        }
        Icone::Lua => {
            // circulo de fora aberto a direita e em cima, fechado pela curva de dentro
            let mut v = arco(10.0, 10.0, 7.0, 10.0, 260.0);
            let (fim, ini) = (v[v.len() - 1], v[0]);
            let (cx, cy, raio) = (13.2, 6.8, 4.9);
            let ang = |(x, y): (f32, f32)| (y - cy).atan2(x - cx).to_degrees();
            v.extend(arco(cx, cy, raio, ang(fim).rem_euclid(360.0), ang(ini)));
            v.push(ini);
            l(&v);
        }
        Icone::Subir => l(&[(5.0, 12.5), (10.0, 7.5), (15.0, 12.5)]),
        Icone::Descer => l(&[(5.0, 7.5), (10.0, 12.5), (15.0, 7.5)]),
        Icone::Checar => {
            l(&arco(10.0, 10.0, 6.5, -40.0, 260.0));
            l(&[(15.5, 2.5), (15.0, 6.0), (11.5, 5.5)]);
        }
    }
}

/// Botao so com icone; o texto aparece ao passar o mouse e para leitores de tela.
pub fn botao_icone(
    ui: &mut egui::Ui,
    p: &Paleta,
    qual: Icone,
    dica: &str,
    ativo: bool,
) -> Response {
    let sentido = if ativo {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(28.0), sentido);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ativo, dica));
    let em_cima = ativo && (resp.hovered() || resp.has_focus());
    let cor = match (ativo, em_cima, qual) {
        (false, ..) => p.fraco.gamma_multiply(0.35),
        (_, true, Icone::Remover) => p.vermelho,
        (_, true, _) => p.preco,
        _ => p.fraco,
    };
    if em_cima {
        ui.painter().rect_filled(r, 6.0, p.suave);
    }
    icone(
        ui.painter(),
        Rect::from_center_size(r.center(), Vec2::splat(18.0)),
        qual,
        cor,
    );
    if ativo {
        resp.on_hover_text(dica)
    } else {
        resp
    }
}

/// Texto cortado com "…" em ate `linhas` linhas.
pub fn cortado(
    ui: &egui::Ui,
    t: &str,
    fonte: FontId,
    cor: Color32,
    largura: f32,
    linhas: usize,
) -> Arc<Galley> {
    let mut job = egui::text::LayoutJob::simple(t.to_string(), fonte, cor, largura);
    job.wrap.max_rows = linhas;
    job.wrap.break_anywhere = linhas == 1;
    ui.painter().layout_job(job)
}

/// Separa "1.249,90" em ("1.249", "90").
pub fn partes_preco(centavos: i64) -> (String, String) {
    let t = reais(centavos);
    match t.rsplit_once(',') {
        Some((a, b)) => (a.to_string(), b.to_string()),
        None => (t, String::new()),
    }
}

/// Preco no estilo etiqueta de gondola: "R$" e centavos pequenos no alto. Com `destaque`,
/// sobre a etiqueta amarela. Devolve o retangulo ocupado.
pub fn preco(
    pt: &egui::Painter,
    canto: Pos2,
    centavos: i64,
    tam: f32,
    destaque: bool,
    p: &Paleta,
) -> Rect {
    let (a, b) = partes_preco(centavos);
    let cor = if destaque { ETIQUETA_TEXTO } else { p.preco };
    let g = |t: String, f: f32| pt.layout_no_wrap(t, negrito(f), cor);
    let (rs, inteiro, cent) = (
        g("R$".into(), tam * 0.5),
        g(a, tam),
        g(format!(",{b}"), tam * 0.58),
    );
    let borda = if destaque {
        vec2(8.0, 1.0)
    } else {
        vec2(0.0, 1.0)
    };
    let w = rs.size().x + 3.0 + inteiro.size().x + 1.0 + cent.size().x;
    let r = Rect::from_min_size(canto, vec2(w, inteiro.size().y) + 2.0 * borda);
    if destaque {
        pt.rect_filled(r, CornerRadius::same(4), AMARELO);
    }
    let o = r.min + borda;
    // alinha pelo alto dos algarismos, nao pelo alto da linha
    let x1 = o.x + rs.size().x + 3.0;
    let x2 = x1 + inteiro.size().x + 1.0;
    pt.galley(pos2(o.x, o.y + tam * 0.13), rs, cor);
    pt.galley(pos2(x1, o.y), inteiro, cor);
    pt.galley(pos2(x2, o.y + tam * 0.10), cent, cor);
    r
}

/// Foto do produto sobre fundo branco; sem foto, um quadro com a primeira letra do nome.
pub fn foto(ui: &egui::Ui, r: Rect, uri: Option<&String>, nome: &str, alfa: u8, p: &Paleta) {
    let raio = CornerRadius::same(if r.width() > 60.0 { 8 } else { 5 });
    let Some(uri) = uri else {
        ui.painter().rect_filled(r, raio, p.suave);
        let letra = nome
            .chars()
            .next()
            .unwrap_or('?')
            .to_uppercase()
            .to_string();
        ui.painter().text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            letra,
            negrito(r.width() * 0.4),
            p.fraco,
        );
        return;
    };
    ui.painter().rect_filled(r, raio, Color32::WHITE);
    let caixa = r.shrink((r.width() / 16.0).max(2.0));
    let img = egui::Image::new(uri.clone())
        .fit_to_exact_size(caixa.size())
        .maintain_aspect_ratio(true);
    let tam = img
        .load_and_calc_size(ui, caixa.size())
        .unwrap_or(caixa.size());
    img.tint(Color32::from_white_alpha(alfa))
        .paint_at(ui, Rect::from_center_size(r.center(), tam));
}

/// Foto pequena dentro de uma linha.
pub fn foto_linha(
    ui: &mut egui::Ui,
    fotos: &HashMap<String, String>,
    bc: &str,
    nome: &str,
    lado: f32,
    p: &Paleta,
) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(lado), Sense::hover());
    if ui.is_rect_visible(r) {
        foto(ui, r, fotos.get(bc), nome, 255, p);
    }
}

/// Chave liga/desliga (no lugar da caixa de marcar).
pub fn chave(ui: &mut egui::Ui, ligada: &mut bool, nome: &str) -> Response {
    let (r, mut resp) = ui.allocate_exact_size(vec2(36.0, 20.0), Sense::click());
    if resp.clicked() {
        *ligada = !*ligada;
        resp.mark_changed();
    }
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *ligada, nome)
    });
    let t = ui.ctx().animate_bool_responsive(resp.id, *ligada);
    let desligada = Color32::from_rgb(0x7C, 0x88, 0xA8);
    let mut cor = desligada.lerp_to_gamma(super::tema::ligado(ui.ctx()), t);
    if !ui.is_enabled() {
        cor = cor.gamma_multiply(0.45);
    }
    let pt = ui.painter();
    pt.rect_filled(r, 10.0, cor);
    if resp.hovered() || resp.has_focus() {
        pt.rect_stroke(
            r.expand(2.0),
            12.0,
            Stroke::new(1.0, cor),
            egui::StrokeKind::Inside,
        );
    }
    let x = egui::lerp((r.left() + 10.0)..=(r.right() - 10.0), t);
    pt.circle_filled(pos2(x, r.center().y), 7.0, Color32::WHITE);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Grupo de opcoes lado a lado, uma escolhida. Devolve true se mudou.
pub fn opcoes<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    p: &Paleta,
    atual: &mut T,
    itens: &[(T, String)],
) -> bool {
    let mut mudou = false;
    egui::Frame::new()
        .fill(p.suave)
        .corner_radius(7)
        .inner_margin(3)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (v, t) in itens {
                    let sel = *atual == *v;
                    let fonte = if sel {
                        negrito(13.0)
                    } else {
                        FontId::proportional(13.0)
                    };
                    let cor = if sel { p.preco } else { p.texto };
                    let g = ui.painter().layout_no_wrap(t.clone(), fonte, cor);
                    let (r, resp) =
                        ui.allocate_exact_size(vec2(g.size().x + 20.0, 26.0), Sense::click());
                    resp.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::Button, true, sel, t)
                    });
                    if sel {
                        ui.painter().rect_filled(r, 5.0, p.cartao);
                    } else if resp.hovered() || resp.has_focus() {
                        ui.painter()
                            .rect_filled(r, 5.0, p.cartao.gamma_multiply(0.5));
                    }
                    ui.painter().galley(r.center() - g.size() / 2.0, g, cor);
                    if resp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                        && !sel
                    {
                        *atual = *v;
                        mudou = true;
                    }
                }
            });
        });
    mudou
}

/// Botao principal da tela (azul cheio).
pub fn principal(t: &str) -> egui::Button<'static> {
    egui::Button::new(
        RichText::new(t.to_string())
            .font(negrito(14.0))
            .color(Color32::WHITE),
    )
    .fill(AZUL)
    .stroke(Stroke::new(1.0, AZUL))
}

/// Botao que remove (nas janelas de confirmacao).
pub fn perigo(t: &str) -> egui::Button<'static> {
    egui::Button::new(
        RichText::new(t.to_string())
            .font(negrito(14.0))
            .color(Color32::WHITE),
    )
    .fill(VERMELHO)
    .stroke(Stroke::new(1.0, VERMELHO))
}

/// Quadro branco com borda, a base de todas as listas e grupos.
pub fn quadro(p: &Paleta) -> egui::Frame {
    egui::Frame::new()
        .fill(p.cartao)
        .stroke(Stroke::new(1.0, p.borda))
        .corner_radius(10)
}

/// Janela de confirmacao ou de edicao, por cima de tudo.
pub fn janela(ctx: &egui::Context, id: &str) -> egui::Modal {
    egui::Modal::new(egui::Id::unique(id)).frame(
        egui::Frame::popup(&ctx.global_style())
            .corner_radius(12)
            .inner_margin(20),
    )
}

/// Linha fina que separa itens dentro de um quadro (largura toda).
pub fn divisa(ui: &mut egui::Ui, p: &Paleta) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .hline(r.x_range(), r.center().y, Stroke::new(1.0, p.borda));
}

/// Linha fina no alto da celula de uma tabela, ligando com a da coluna seguinte.
pub fn divisa_celula(ui: &egui::Ui, p: &Paleta) {
    let r = ui
        .max_rect()
        .expand2(vec2(ui.spacing().item_spacing.x, 0.0));
    ui.painter()
        .with_clip_rect(ui.clip_rect().expand2(vec2(8.0, 0.0)))
        .hline(r.x_range(), r.top(), Stroke::new(1.0, p.borda));
}

fn largura_guardada(ui: &egui::Ui, id: egui::Id) -> f32 {
    ui.ctx().data(|d| d.get_temp(id)).unwrap_or(0.0)
}

/// Encosta o conteudo na direita, na ordem natural (esquerda para a direita). A largura
/// vem do quadro anterior; na primeira vez o quadro e refeito, sem piscar.
fn direita<R>(ui: &mut egui::Ui, id: egui::Id, f: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let w = largura_guardada(ui, id);
    ui.add_space((ui.available_width() - w).max(0.0));
    let r = ui.scope(|ui| ui.horizontal(f).inner);
    let novo = r.response.rect.width();
    if (novo - w).abs() > 0.5 {
        ui.ctx().data_mut(|d| d.insert_temp(id, novo));
        ui.ctx().request_discard("largura do lado direito");
    }
    r.inner
}

/// Titulo da tela com um complemento e, a direita, os controles. Se nao couberem na mesma
/// linha, os controles descem.
pub fn titulo<R>(
    ui: &mut egui::Ui,
    p: &Paleta,
    t: &str,
    sub: &str,
    f: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let id = egui::Id::unique(("titulo", t));
    let total = ui.available_width();
    let mede = |fonte: FontId, t: &str| {
        ui.painter()
            .layout_no_wrap(t.to_string(), fonte, p.texto)
            .size()
            .x
    };
    let esquerda = mede(negrito(24.0), t) + mede(FontId::proportional(14.5), sub) + 40.0;
    let cabe = esquerda + largura_guardada(ui, id) <= total;
    let rotulos = |ui: &mut egui::Ui| {
        ui.label(RichText::new(t).font(negrito(24.0)).color(p.texto));
        if !sub.is_empty() {
            ui.add_space(4.0);
            ui.label(RichText::new(sub).color(p.fraco));
        }
    };
    let r = if cabe {
        ui.horizontal(|ui| {
            ui.set_min_height(38.0);
            rotulos(ui);
            direita(ui, id, f)
        })
        .inner
    } else {
        ui.horizontal(rotulos);
        ui.horizontal(|ui| direita(ui, id, f)).inner
    };
    ui.add_space(8.0);
    r
}

/// Grupo de ajustes: quadro com titulo; as linhas entram com `ajuste`.
pub fn grupo(ui: &mut egui::Ui, p: &Paleta, t: &str, f: impl FnOnce(&mut egui::Ui)) {
    quadro(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(16, 11))
            .show(ui, |ui| {
                ui.label(RichText::new(t).font(negrito(16.0)).color(p.texto))
            });
        f(ui);
    });
    ui.add_space(6.0);
}

/// Uma linha de grupo: nome e explicacao a esquerda, controle a direita.
pub fn ajuste<R>(
    ui: &mut egui::Ui,
    p: &Paleta,
    nome: &str,
    dica: &str,
    f: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    divisa(ui, p);
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(16, 8))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let id = egui::Id::unique(("ajuste", nome));
            let total = ui.available_width();
            let textos = |ui: &mut egui::Ui, w: f32| {
                // so o nome: centralizado na altura do controle
                if dica.is_empty() {
                    ui.label(RichText::new(nome).color(p.texto));
                    return;
                }
                ui.vertical(|ui| {
                    ui.set_max_width(w);
                    ui.label(RichText::new(nome).color(p.texto));
                    if !dica.is_empty() {
                        ui.label(RichText::new(dica).size(12.5).color(p.fraco));
                    }
                });
            };
            let sobra = total - largura_guardada(ui, id) - 16.0;
            if sobra >= 130.0 {
                ui.horizontal(|ui| {
                    ui.set_min_height(34.0);
                    textos(ui, sobra);
                    direita(ui, id, f)
                })
                .inner
            } else {
                textos(ui, total);
                ui.horizontal(|ui| direita(ui, id, f)).inner
            }
        })
        .inner
}

/// Par "nome ... valor" das Estatisticas.
pub fn par(ui: &mut egui::Ui, p: &Paleta, nome: &str, valor: &str) {
    divisa(ui, p);
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(16, 8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(nome).color(p.texto));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(valor).font(negrito(14.0)).color(p.texto));
                });
            });
        });
}

/// Campo de busca com a lupa.
pub fn busca(
    ui: &mut egui::Ui,
    p: &Paleta,
    texto: &mut String,
    dica: &str,
    largura: f32,
) -> Response {
    let r = ui.add(
        egui::TextEdit::singleline(texto)
            .hint_text(dica)
            .char_limit(super::formulario::LIMITE_CAMPO)
            .desired_width(largura)
            .margin(egui::Margin {
                left: 32,
                right: 8,
                top: 6,
                bottom: 6,
            }),
    );
    super::campo::menu(&r, texto, super::formulario::LIMITE_CAMPO);
    let c = pos2(r.rect.left() + 18.0, r.rect.center().y);
    icone(
        ui.painter(),
        Rect::from_center_size(c, Vec2::splat(16.0)),
        Icone::Lupa,
        p.fraco,
    );
    r
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn preco_em_partes() {
        assert_eq!(partes_preco(2049), ("20".into(), "49".into()));
        assert_eq!(partes_preco(124_990), ("1.249".into(), "90".into()));
        assert_eq!(partes_preco(5), ("0".into(), "05".into()));
    }
}
