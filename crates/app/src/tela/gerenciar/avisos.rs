//! Aba Avisos: por dia, lidos e nao lidos.

use super::*;
use crate::tela::pecas;

/// "Hoje", "Ontem" ou a data do aviso.
fn dia_do_aviso(quando: &str, hoje: chrono::NaiveDate) -> String {
    let Some(d) = quando
        .get(..10)
        .and_then(|t| chrono::NaiveDate::parse_from_str(t, "%Y-%m-%d").ok())
    else {
        return "Sem data".into();
    };
    match (hoje - d).num_days() {
        0 => "Hoje".into(),
        1 => "Ontem".into(),
        _ if chrono::Datelike::year(&d) == chrono::Datelike::year(&hoje) => {
            d.format("%d/%m").to_string()
        }
        _ => d.format("%d/%m/%Y").to_string(),
    }
}

/// O que a pessoa pediu num aviso.
enum Pedido {
    Abrir(i64, String, bool),
    Ler(i64),
}

impl App {
    pub(in crate::tela) fn aba_avisos(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        p: &Paleta,
    ) {
        let n = self.ger.nao_lidos;
        let sub = if n == 1 {
            "1 não lido".to_string()
        } else {
            format!("{n} não lidos")
        };
        let todos_lidos = pecas::titulo(ui, p, "Avisos", &sub, |ui| {
            let itens = [(false, "Não lidos".to_string()), (true, "Todos".into())];
            pecas::opcoes(ui, p, &mut self.ger.mostrar_todos, &itens);
            ui.add_enabled(n > 0, egui::Button::new("Marcar todos como lidos"))
                .clicked()
        });
        if todos_lidos {
            self.executar(ctx, |b| b.marcar_lido(None).map(|_| String::new()));
        }
        let hoje = chrono::Local::now().date_naive();
        let mut grupos: Vec<(String, Vec<&AvisoDb>)> = Vec::new();
        for a in &self.ger.avisos {
            if a.lido && !self.ger.mostrar_todos {
                continue;
            }
            let dia = dia_do_aviso(&a.quando, hoje);
            match grupos.last_mut() {
                Some((d, v)) if *d == dia => v.push(a),
                _ => grupos.push((dia, vec![a])),
            }
        }
        let mut pedido = None;
        let largura = ui.available_width();
        crate::tela::ate_a_borda(ui, 0.0, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("avisos")
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.set_max_width(largura);
                    if grupos.is_empty() {
                        ui.label(
                            RichText::new(if self.ger.mostrar_todos {
                                "Nenhum aviso ainda. Quando um preço mudar, ele aparece aqui."
                            } else {
                                "Nenhum aviso novo. Os já lidos ficam em Todos."
                            })
                            .color(p.fraco),
                        );
                    }
                    for (dia, avisos) in &grupos {
                        ui.label(RichText::new(dia).font(negrito(15.0)).color(p.texto));
                        ui.add_space(2.0);
                        pecas::quadro(p).show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            for (i, a) in avisos.iter().enumerate() {
                                if i > 0 {
                                    pecas::divisa(ui, p);
                                }
                                if let Some(x) = self.linha_aviso(ui, p, a) {
                                    pedido = Some(x);
                                }
                            }
                        });
                        ui.add_space(12.0);
                    }
                });
        });
        match pedido {
            Some(Pedido::Ler(id)) => {
                self.executar(ctx, move |b| b.marcar_lido(Some(id)).map(|_| String::new()));
            }
            Some(Pedido::Abrir(id, bc, lido)) => {
                if !lido {
                    self.executar(ctx, move |b| b.marcar_lido(Some(id)).map(|_| String::new()));
                }
                self.selecionado = Some(bc);
                self.aba = Aba::Historico;
            }
            None => {}
        }
    }

    /// Um aviso: bolinha de nao lido, foto, nome, hora e o que mudou.
    fn linha_aviso(&self, ui: &mut egui::Ui, p: &Paleta, a: &AvisoDb) -> Option<Pedido> {
        let mut pedido = None;
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(14, 9))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    let (r, _) =
                        ui.allocate_exact_size(egui::vec2(8.0, 46.0), egui::Sense::hover());
                    if !a.lido {
                        ui.painter().circle_filled(r.center(), 4.0, p.preco);
                    }
                    pecas::foto_linha(ui, &self.fotos, &a.barcode, &a.nome, 46.0, p);

                    // janela estreita: os precos vao no texto, embaixo do nome
                    let cabe = ui.available_width() >= 560.0;
                    let botao = match (a.lido, cabe) {
                        (true, _) => 0.0,
                        (false, true) => 166.0,
                        (false, false) => 64.0,
                    };
                    let numeros = match (a.anterior, a.novo) {
                        (Some(_), Some(_)) if cabe => 220.0,
                        _ => 0.0,
                    };
                    let w = (ui.available_width() - botao - numeros).max(120.0);
                    ui.allocate_ui_with_layout(
                        egui::vec2(w, 46.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(w);
                            ui.spacing_mut().item_spacing.y = 3.0;
                            ui.add_space(3.0);
                            let r = ui.add(
                                egui::Label::new(
                                    RichText::new(&a.nome).font(negrito(14.5)).color(p.texto),
                                )
                                .truncate()
                                .sense(egui::Sense::click()),
                            );
                            if r.on_hover_text("abrir o histórico")
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                pedido = Some(Pedido::Abrir(a.id, a.barcode.clone(), a.lido));
                            }
                            let hora = a.quando.get(11..16).unwrap_or("");
                            // com os dois precos ao lado, repetir o texto seria demais
                            let t = if numeros > 0.0 {
                                let mudou = if a.novo < a.anterior {
                                    "baixou"
                                } else {
                                    "subiu"
                                };
                                let mut t = format!("{hora} · o preço {mudou}");
                                if let Some((_, resto)) = a.texto.split_once(" · ") {
                                    t.push_str(&format!(" · {resto}"));
                                }
                                t
                            } else {
                                format!("{hora} · {}", a.texto)
                            };
                            ui.add(
                                egui::Label::new(RichText::new(&t).size(13.0).color(p.fraco))
                                    .truncate(),
                            )
                            .on_hover_text(&a.texto);
                        },
                    );
                    if numeros > 0.0
                        && let (Some(x), Some(y)) = (a.anterior, a.novo)
                    {
                        mudanca(ui, p, (x, y), unidade_do_aviso(&a.texto), numeros - 12.0);
                    }
                    if !a.lido
                        && ui
                            .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.button(if cabe { "Marcar como lido" } else { "Lido" })
                            })
                            .inner
                            .clicked()
                    {
                        pedido = Some(Pedido::Ler(a.id));
                    }
                });
            });
        pedido
    }
}

/// "/kg" ou "/L" no fim da primeira parte do texto do aviso; vazio = preco da embalagem.
fn unidade_do_aviso(texto: &str) -> &str {
    let mudanca = texto.split(" · ").next().unwrap_or("");
    mudanca.rfind('/').map_or("", |i| &mudanca[i..])
}

/// Preco antigo riscado, o novo em destaque e a variacao.
fn mudanca(ui: &mut egui::Ui, p: &Paleta, (antes, agora): (i64, i64), un: &str, w: f32) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(w, 46.0), egui::Sense::hover());
    let pt = ui.painter();
    let velho = pt.layout_no_wrap(reais(antes), egui::FontId::proportional(13.5), p.fraco);
    let novo = pt.layout_no_wrap(format!("R$ {}{un}", reais(agora)), negrito(17.0), p.texto);
    let y = r.center().y;
    let q = egui::Align2::LEFT_CENTER.anchor_size(egui::pos2(r.left(), y), velho.size());
    pt.galley(q.min, velho, p.fraco);
    pt.hline(q.x_range(), y + 1.0, egui::Stroke::new(1.0, p.fraco));
    let q2 = egui::Align2::LEFT_CENTER.anchor_size(egui::pos2(q.right() + 8.0, y), novo.size());
    pt.galley(q2.min, novo, p.texto);
    if antes > 0 && antes != agora {
        let v = (agora - antes) as f64 * 100.0 / antes as f64;
        let (t, cor) = if v < 0.0 {
            (format!("▼ {:.0}%", -v), p.verde)
        } else {
            (format!("▲ {v:.0}%"), p.vermelho)
        };
        pt.text(
            egui::pos2(r.right(), y),
            egui::Align2::RIGHT_CENTER,
            t,
            negrito(13.0),
            cor,
        );
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn dias_dos_avisos() {
        let hoje = chrono::NaiveDate::from_ymd_opt(2026, 1, 2).unwrap();
        let d = |t: &str| dia_do_aviso(t, hoje);
        assert_eq!(d("2026-01-02T08:00:00-03:00"), "Hoje");
        assert_eq!(d("2026-01-01T23:59:00-03:00"), "Ontem");
        assert_eq!(d("2025-12-30T10:00:00-03:00"), "30/12/2025");
        assert_eq!(d("lixo"), "Sem data");
    }
}
