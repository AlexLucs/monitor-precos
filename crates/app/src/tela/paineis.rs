//! Paineis da janela principal: lista de produtos, Historico e Comparar.

use super::*;

impl App {
    pub(super) fn produtos(&mut self, ui: &mut egui::Ui, p: &tema::Paleta) {
        let mut lista = filtrar(&self.cartoes, &self.busca);
        ordenar(&mut lista, self.ordem);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Produtos monitorados")
                        .font(negrito(20.0))
                        .color(p.texto),
                );
                let ultima = self
                    .cartoes
                    .iter()
                    .filter_map(|c| c.quando.as_deref())
                    .max()
                    .map(modelo::data_curta)
                    .unwrap_or_else(|| "—".into());
                ui.label(
                    RichText::new(format!(
                        "{} produtos · última checagem {ultima}",
                        self.cartoes.len()
                    ))
                    .color(p.fraco),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                egui::ComboBox::from_id_salt("ordem")
                    .selected_text(format!("Ordenar: {}", self.ordem.texto()))
                    .show_ui(ui, |ui| {
                        for o in Ordem::TODAS {
                            ui.selectable_value(&mut self.ordem, o, o.texto());
                        }
                    });
            });
        });
        ui.add_space(10.0);
        if self.cartoes.is_empty() && !self.carregando {
            ui.label(
                RichText::new(
                    "Nenhum produto ainda. Escolha as lojas na aba Lojas e adicione produtos na aba\n\
                     Cadastro (ou importe os dados do script Python com monitor-precos --importar <pasta>).",
                )
                .color(p.fraco),
            );
            return;
        }
        let fotos = &self.fotos;
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                if let Some(bc) = vitrine::grade(ui, &lista, p, fotos) {
                    self.selecionado = Some(bc);
                    self.aba = Aba::Historico;
                }
            });
    }

    pub(super) fn lista_lateral(&mut self, ui: &mut egui::Ui, multipla: bool) {
        let mut lista = filtrar(&self.cartoes, &self.busca);
        ordenar(&mut lista, Ordem::Nome);
        let un_ref = self
            .comparar
            .first()
            .and_then(|b| self.cartoes.iter().find(|c| &c.barcode == b))
            .and_then(unidade);
        egui::ScrollArea::vertical()
            .id_salt(("lista", multipla))
            .show(ui, |ui| {
                for c in lista {
                    if multipla {
                        let marcado = self.comparar.contains(&c.barcode);
                        let pode = marcado
                            || (self.comparar.len() < 8
                                && (un_ref.is_none() || unidade(c) == un_ref));
                        let mut m = marcado;
                        let r = ui.add_enabled(pode, egui::Checkbox::new(&mut m, &c.nome));
                        let r = if pode {
                            r
                        } else {
                            r.on_disabled_hover_text("até 8 produtos, todos da mesma unidade")
                        };
                        if r.changed() {
                            if m {
                                self.comparar.push(c.barcode.clone());
                            } else {
                                self.comparar.retain(|b| b != &c.barcode);
                            }
                        }
                    } else if ui
                        .selectable_label(
                            self.selecionado.as_deref() == Some(c.barcode.as_str()),
                            &c.nome,
                        )
                        .clicked()
                    {
                        self.selecionado = Some(c.barcode.clone());
                    }
                }
            });
    }

    pub(super) fn controles(&mut self, ui: &mut egui::Ui, escala: bool) {
        ui.horizontal(|ui| {
            for (d, nome) in historico::PERIODOS {
                ui.selectable_value(&mut self.periodo, d, nome);
            }
            if escala {
                ui.separator();
                ui.selectable_value(&mut self.por_unidade, false, "Preço");
                ui.selectable_value(&mut self.por_unidade, true, "R$ por unidade");
            }
        });
    }

    pub(super) fn historico(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: &tema::Paleta) {
        if self.selecionado.is_none() {
            self.selecionado = self.cartoes.first().map(|c| c.barcode.clone());
        }
        egui::Panel::left("lista_hist")
            .resizable(false)
            .exact_size(220.0)
            .show(ui, |ui| self.lista_lateral(ui, false));
        let Some(bc) = self.selecionado.clone() else {
            return;
        };
        let Some(c) = self.cartoes.iter().find(|c| c.barcode == bc).cloned() else {
            if !self.carregando {
                ui.label(
                    RichText::new(
                        "Este produto está pausado ou foi removido. Escolha outro na lista ao lado, \
                         ou ligue-o de novo na aba Cadastro.",
                    )
                    .color(p.fraco),
                );
            }
            return;
        };
        self.pedir_series(ctx, vec![bc.clone()]);
        ui.label(RichText::new(&c.nome).font(negrito(20.0)).color(p.texto));
        self.controles(ui, true);
        let serie = self.series.get(&bc).cloned().unwrap_or_default();
        ui.horizontal(|ui| {
            if ui
                .button("Exportar")
                .on_hover_text("grava o gráfico em .html e os pontos em .csv")
                .clicked()
            {
                let un = if self.por_unidade {
                    format!(
                        "R$/{}",
                        unidade(&c)
                            .map(nucleo::valores::Unidade::sigla)
                            .unwrap_or("un")
                    )
                } else {
                    "R$".into()
                };
                let s = vec![serie_exportar(&c, &serie, self.por_unidade)];
                let alvo = c.alvo.and_then(|a| {
                    if self.por_unidade {
                        modelo::por_unidade(&c, a)
                    } else {
                        Some(a)
                    }
                });
                self.exportar(ctx, &c.nome, &un, &s, alvo);
            }
            let mut t = format!("{} checagens no período", serie.len());
            if let Some(n) = self.fora_da_base.get(&bc).filter(|n| **n > 0) {
                t.push_str(&format!(" · {n} em outra unidade não aparecem"));
            }
            ui.label(RichText::new(t).color(p.fraco));
        });
        self.aviso_exportado(ui, p);
        let marcada = historico::grafico_produto(ui, &c, &serie, self.por_unidade, p);
        self.pedir_lojas(ctx, &bc, marcada);
        // so mostra quando a resposta e deste produto
        let lojas = self
            .lojas_prod
            .as_ref()
            .filter(|l| marcada.is_none_or(|m| m == l.checagem))
            .cloned();
        // tabelas numa rolagem so, da largura toda, com a barra no extremo direito
        ui.add_space(8.0);
        super::ate_a_borda(ui, 0.0, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(("abaixo_grafico", c.barcode.clone()))
                .auto_shrink(false)
                .show(ui, |ui| {
                    if let Some(l) = lojas {
                        historico::tabela_lojas(ui, &c, &l, p);
                        ui.add_space(12.0);
                    }
                    historico::tabela(ui, &c, &serie, p);
                });
        });
    }

    pub(super) fn comparar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: &tema::Paleta) {
        egui::Panel::left("lista_comp")
            .resizable(false)
            .exact_size(240.0)
            .show(ui, |ui| {
                ui.label(RichText::new("Até 8 produtos da mesma unidade").color(p.fraco));
                self.lista_lateral(ui, true)
            });
        ui.label(
            RichText::new("Comparar (R$ por unidade)")
                .font(negrito(20.0))
                .color(p.texto),
        );
        self.controles(ui, false);
        ui.horizontal(|ui| {
            if !self.comparar.is_empty()
                && ui
                    .button("Exportar")
                    .on_hover_text("grava o gráfico em .html e os pontos em .csv")
                    .clicked()
            {
                let s: Vec<crate::exportar::Serie> = self
                    .comparar
                    .iter()
                    .filter_map(|b| {
                        let c = self.cartoes.iter().find(|c| &c.barcode == b)?;
                        let pts = self.series.get(b).map(Vec::as_slice).unwrap_or(&[]);
                        Some(serie_exportar(c, pts, true))
                    })
                    .collect();
                self.exportar(ctx, "Comparação", "R$ por unidade", &s, None);
            }
        });
        self.aviso_exportado(ui, p);
        if self.comparar.is_empty() {
            ui.label(RichText::new("Marque os produtos na lista ao lado.").color(p.fraco));
            return;
        }
        self.pedir_series(ctx, self.comparar.clone());
        let itens: Vec<(&Cartao, &[PontoSerie])> = self
            .comparar
            .iter()
            .filter_map(|b| {
                let c = self.cartoes.iter().find(|c| &c.barcode == b)?;
                Some((c, self.series.get(b).map(Vec::as_slice).unwrap_or(&[])))
            })
            .collect();
        historico::grafico_comparar(ui, &itens, p);
    }
}
