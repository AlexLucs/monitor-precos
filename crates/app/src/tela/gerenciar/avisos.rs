//! Aba Avisos: lista, lidos e nao lidos.

use super::*;

impl App {
    pub(in crate::tela) fn aba_avisos(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        p: &Paleta,
    ) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Avisos").font(negrito(20.0)).color(p.texto));
            ui.label(RichText::new(format!("{} não lidos", self.ger.nao_lidos)).color(p.fraco));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(
                        self.ger.nao_lidos > 0,
                        egui::Button::new("Marcar todos como lidos"),
                    )
                    .clicked()
                {
                    self.executar(ctx, |b| b.marcar_lido(None).map(|_| String::new()));
                }
                let t = if self.ger.mostrar_todos {
                    "Só não lidos"
                } else {
                    "Mostrar todos"
                };
                if ui.button(t).clicked() {
                    self.ger.mostrar_todos = !self.ger.mostrar_todos;
                }
            });
        });
        ui.add_space(8.0);
        let mut abrir: Option<(i64, String, bool)> = None;
        let mut ler: Option<i64> = None;
        egui::ScrollArea::vertical()
            .id_salt("avisos")
            .auto_shrink(false)
            .show(ui, |ui| {
                let lista = self
                    .ger
                    .avisos
                    .iter()
                    .filter(|a| self.ger.mostrar_todos || !a.lido);
                let mut algum = false;
                for a in lista {
                    algum = true;
                    egui::Frame::new()
                        .fill(p.cartao)
                        .stroke(egui::Stroke::new(1.0, if a.lido { p.borda } else { AZUL }))
                        .corner_radius(8)
                        .inner_margin(10)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let cor = match (a.anterior, a.novo) {
                                    (Some(x), Some(y)) if y < x => VERDE,
                                    (Some(x), Some(y)) if y > x => VERMELHO,
                                    _ => p.texto,
                                };
                                let r = ui.add(
                                    egui::Label::new(
                                        RichText::new(&a.nome).font(negrito(14.0)).color(cor),
                                    )
                                    .sense(egui::Sense::click()),
                                );
                                if r.on_hover_text("abrir o histórico").clicked() {
                                    abrir = Some((a.id, a.barcode.clone(), a.lido));
                                }
                                ui.label(
                                    RichText::new(super::super::modelo::data_curta(&a.quando))
                                        .color(p.fraco),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if !a.lido && ui.button("Marcar como lido").clicked() {
                                            ler = Some(a.id);
                                        }
                                    },
                                );
                            });
                            ui.label(RichText::new(&a.texto).color(if a.lido {
                                p.fraco
                            } else {
                                p.texto
                            }));
                        });
                    ui.add_space(6.0);
                }
                if !algum {
                    ui.label(RichText::new("nenhum aviso").color(p.fraco));
                }
            });
        if let Some(id) = ler {
            self.executar(ctx, move |b| b.marcar_lido(Some(id)).map(|_| String::new()));
        }
        if let Some((id, bc, lido)) = abrir {
            if !lido {
                self.executar(ctx, move |b| b.marcar_lido(Some(id)).map(|_| String::new()));
            }
            self.selecionado = Some(bc);
            self.aba = Aba::Historico;
        }
    }
}
