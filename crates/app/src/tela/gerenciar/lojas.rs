//! Aba Lojas: lojas da regiao pelo CEP, ligar e ordenar.

use super::*;

impl App {
    pub(in crate::tela) fn aba_lojas(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        p: &Paleta,
    ) {
        ui.label(RichText::new("Lojas").font(negrito(20.0)).color(p.texto));
        ui.label(
            RichText::new(
                "Informe o CEP para ver as lojas da sua região. Marque as que quer monitorar e \
                 use as setas para a ordem. Lojas de outras regiões entram por \"Escolher entre todas as lojas\".",
            )
            .color(p.fraco),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label("CEP");
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.ger.cep)
                    .hint_text("00000-000")
                    .char_limit(crate::tela::formulario::LIMITE_CEP)
                    .desired_width(120.0),
            );
            crate::tela::campo::menu(&r, &mut self.ger.cep, crate::tela::formulario::LIMITE_CEP);
            let pode = !self.ger.buscando_lojas;
            if ui
                .add_enabled(
                    pode,
                    egui::Button::new(RichText::new("Buscar lojas").color(Color32::WHITE))
                        .fill(AZUL),
                )
                .clicked()
            {
                self.ger.buscando_lojas = true;
                let (cep, tx, banco, ctx) = (
                    self.ger.cep.clone(),
                    self.tx.clone(),
                    self.banco.clone(),
                    ctx.clone(),
                );
                std::thread::spawn(move || {
                    let _ = tx.send(Msg::Ger(MsgG::LojasApi(buscar_lojas(&banco, &cep))));
                    ctx.request_repaint();
                });
            }
            if self.ger.buscando_lojas {
                ui.spinner();
            }
        });
        ui.add_space(4.0);
        if ui
            .button("Escolher entre todas as lojas")
            .on_hover_text("a lista completa do site, por estado e cidade; as escolhidas são checadas mesmo sem entregar no seu CEP")
            .clicked()
        {
            self.abrir_catalogo(ctx);
        }
        self.janela_catalogo(ctx, p);
        self.janela_remover_loja(ctx, p);
        let mut remover: Option<(String, String)> = None;
        ui.add_space(8.0);
        let n = self.ger.lojas.len();
        let mut mover: Option<(usize, usize)> = None;
        let mut mudou = false;
        crate::tela::ate_a_borda(ui, 50.0, |ui| {
            use egui_extras::{Column, TableBuilder};
            let altura = ui.available_height();
            TableBuilder::new(ui)
                .id_salt("grade_lojas")
                .striped(true)
                .max_scroll_height(altura)
                .min_scrolled_height(0.0)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::auto().at_least(60.0))
                .column(Column::auto().at_least(80.0))
                .column(Column::remainder().at_least(200.0).clip(true))
                .column(Column::auto().at_least(90.0))
                .column(Column::auto().at_least(110.0))
                .column(Column::exact(36.0))
                .column(Column::exact(crate::tela::FOLGA_BARRA))
                .header(24.0, |mut h| {
                    for t in ["Ordem", "Monitorar", "Loja", "Distância", "Situação", "", ""] {
                        h.col(|ui| {
                            ui.label(RichText::new(t).strong().color(p.fraco));
                        });
                    }
                })
                .body(|mut corpo| {
                    for (i, l) in self.ger.lojas.iter_mut().enumerate() {
                        corpo.row(26.0, |mut r| {
                            r.col(|ui| {
                                if ui.add_enabled(i > 0, egui::Button::new("▲").small()).clicked() {
                                    mover = Some((i, i - 1));
                                }
                                if ui.add_enabled(i + 1 < n, egui::Button::new("▼").small()).clicked() {
                                    mover = Some((i, i + 1));
                                }
                            });
                            r.col(|ui| {
                                mudou |= ui.checkbox(&mut l.loja.ativa, "").changed();
                            });
                            r.col(|ui| {
                                ui.label(RichText::new(&l.loja.nome).color(if l.loja.ativa { p.texto } else { p.fraco }));
                            });
                            r.col(|ui| {
                                ui.label(
                                    RichText::new(l.distancia.map(|d| format!("{:.1} km", d).replace('.', ",")).unwrap_or("—".into()))
                                        .color(p.fraco),
                                );
                            });
                            r.col(|ui| {
                                if l.disponivel {
                                    ui.label(RichText::new("entrega").color(VERDE));
                                } else {
                                    ui.label(RichText::new("não entrega").color(VERMELHO)).on_hover_text(
                                        "não entrega no seu CEP; se estiver marcada, o preço é checado do mesmo jeito",
                                    );
                                }
                            });
                            r.col(|ui| {
                                if ui
                                    .small_button(RichText::new("×").color(VERMELHO))
                                    .on_hover_text("remover esta loja da lista")
                                    .clicked()
                                {
                                    remover = Some((l.loja.market_id.clone(), l.loja.nome.clone()));
                                }
                            });
                            r.col(|_| {});
                        });
                    }
                });
            if n == 0 {
                ui.label(RichText::new("nenhuma loja ainda; busque pelo CEP").color(p.fraco));
            }
        });
        if remover.is_some() {
            self.ger.loja_remover = remover;
        }
        if let Some((a, b)) = mover {
            self.ger.lojas.swap(a, b);
            mudou = true;
        }
        if mudou {
            self.ger.lojas_alteradas = true;
        }
        ui.add_space(8.0);
        let ativas = self.ger.lojas.iter().filter(|l| l.loja.ativa).count();
        ui.horizontal(|ui| {
            let pode = self.ger.lojas_alteradas && !self.ger.gravando;
            if ui
                .add_enabled(
                    pode,
                    egui::Button::new(RichText::new("Salvar lojas").color(Color32::WHITE))
                        .fill(AZUL),
                )
                .clicked()
            {
                // monitoradas primeiro, na ordem escolhida
                let mut lista = self.ger.lojas.clone();
                lista.sort_by_key(|l| !l.loja.ativa);
                let ids = self.ger.ids_api.clone();
                self.ger.lojas_alteradas = false;
                let agenda = self.agenda.tx.clone();
                self.executar(ctx, move |b| {
                    b.salvar_lojas_api(&lista, &ids)?;
                    let feito = format!("lojas salvas: {ativas} monitoradas");
                    Ok(recalcular_e_checar(b, &agenda, feito))
                });
            }
            if self.ger.lojas_alteradas && ui.button("Desfazer").clicked() {
                self.ger.lojas = self.ger.lojas_db.clone();
                self.ger.lojas_alteradas = false;
            }
            ui.label(RichText::new(format!("{ativas} monitoradas")).color(p.fraco));
        });
    }

    /// Abre a janela da lista completa; baixa a lista na primeira vez.
    fn abrir_catalogo(&mut self, ctx: &egui::Context) {
        let c = self.ger.catalogo.get_or_insert_with(Catalogo::default);
        c.marcadas.clear();
        c.erro = None;
        if c.lojas.is_none() && !c.carregando {
            c.carregando = true;
            let (tx, ctx) = (self.tx.clone(), ctx.clone());
            std::thread::spawn(move || {
                let r =
                    mateus::lojas::catalogo(&Cliente::novo(API_BASE), Instant::now() + PRAZO_BUSCA);
                let _ = tx.send(Msg::Ger(MsgG::Catalogo(r)));
                ctx.request_repaint();
            });
        }
        self.ger.catalogo_aberto = true;
    }

    /// Janela com todas as lojas: estado, cidade, filtro pelo nome e marcar.
    fn janela_catalogo(&mut self, ctx: &egui::Context, p: &Paleta) {
        if !self.ger.catalogo_aberto {
            return;
        }
        let ja: std::collections::HashSet<String> = self
            .ger
            .lojas
            .iter()
            .map(|l| l.loja.market_id.clone())
            .collect();
        let Some(c) = &mut self.ger.catalogo else {
            return;
        };
        let (mut adicionar, mut fechar) = (false, false);
        let r = egui::Modal::new(egui::Id::unique("catalogo")).show(ctx, |ui| {
            ui.set_width(640.0);
            ui.label(RichText::new("Todas as lojas").font(negrito(18.0)));
            ui.label(
                RichText::new(
                    "Marque as lojas que quer monitorar. As que não entregam no seu CEP também têm o preço checado.",
                )
                .color(p.fraco),
            );
            ui.add_space(6.0);
            if c.carregando {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("baixando a lista de lojas…");
                });
            }
            if let Some(e) = &c.erro {
                ui.label(RichText::new(e).color(VERMELHO));
            }
            if let Some(lojas) = &c.lojas {
                let mut ufs: Vec<&str> = lojas.iter().map(|l| l.uf.as_str()).collect();
                ufs.sort_unstable();
                ufs.dedup();
                let mut cidades: Vec<&str> = lojas
                    .iter()
                    .filter(|l| l.uf == c.uf)
                    .map(|l| l.cidade.as_str())
                    .collect();
                cidades.sort_unstable();
                cidades.dedup();
                ui.horizontal(|ui| {
                    ui.label("Estado");
                    let antes = c.uf.clone();
                    egui::ComboBox::from_id_salt("cat_uf")
                        .selected_text(&c.uf)
                        .show_ui(ui, |ui| {
                            for u in &ufs {
                                ui.selectable_value(&mut c.uf, u.to_string(), *u);
                            }
                        });
                    if c.uf != antes {
                        c.cidade.clear();
                    }
                    ui.label("Cidade");
                    let texto = if c.cidade.is_empty() { "todas" } else { c.cidade.as_str() };
                    egui::ComboBox::from_id_salt("cat_cidade")
                        .selected_text(texto)
                        .width(180.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut c.cidade, String::new(), "todas");
                            for x in &cidades {
                                ui.selectable_value(&mut c.cidade, x.to_string(), *x);
                            }
                        });
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut c.filtro)
                            .hint_text("filtrar pelo nome")
                            .char_limit(crate::tela::formulario::LIMITE_CAMPO)
                            .desired_width(150.0),
                    );
                    crate::tela::campo::menu(&r, &mut c.filtro, crate::tela::formulario::LIMITE_CAMPO);
                });
                ui.checkbox(
                    &mut c.mostrar_todas,
                    "Mostrar também Eletro, Farma, Mais Fraldas, Automotivo e outras que não são mercado",
                );
                let filtro = normalizar(&c.filtro);
                let visiveis: Vec<&mateus::lojas::LojaCatalogo> = lojas
                    .iter()
                    .filter(|l| l.uf == c.uf && (c.cidade.is_empty() || l.cidade == c.cidade))
                    .filter(|l| c.mostrar_todas || mateus::lojas::e_mercado(&l.nome))
                    .filter(|l| filtro.is_empty() || normalizar(&l.nome).contains(&filtro))
                    .collect();
                ui.add_space(4.0);
                egui::ScrollArea::vertical()
                    .id_salt("cat_lista")
                    .max_height(360.0)
                    .show(ui, |ui| {
                        for l in &visiveis {
                            ui.horizontal(|ui| {
                                if ja.contains(&l.id) {
                                    let mut sim = true;
                                    ui.add_enabled(false, egui::Checkbox::new(&mut sim, ""));
                                } else {
                                    let mut m = c.marcadas.contains(&l.id);
                                    if ui.checkbox(&mut m, "").changed() {
                                        if m {
                                            c.marcadas.insert(l.id.clone());
                                        } else {
                                            c.marcadas.remove(&l.id);
                                        }
                                    }
                                }
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(nome_limpo(&l.nome)).color(p.texto));
                                    let mut info = l.cidade.clone();
                                    if !l.endereco.trim().is_empty() {
                                        info = format!("{} · {info}", l.endereco.trim());
                                    }
                                    if ja.contains(&l.id) {
                                        info.push_str(" · já na lista");
                                    }
                                    ui.label(RichText::new(info).small().color(p.fraco));
                                });
                            });
                        }
                        if visiveis.is_empty() {
                            ui.label(RichText::new("nenhuma loja com esse filtro").color(p.fraco));
                        }
                    });
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let n = c.marcadas.len();
                adicionar = ui
                    .add_enabled(
                        n > 0,
                        egui::Button::new(
                            RichText::new(match n {
                                0 | 1 => "Adicionar loja".to_string(),
                                _ => format!("Adicionar {n} lojas"),
                            })
                            .color(Color32::WHITE),
                        )
                        .fill(AZUL),
                    )
                    .clicked();
                fechar = ui.button("Cancelar").clicked();
            });
        });
        if adicionar {
            let novas: Vec<LojaGerenciar> = c
                .lojas
                .iter()
                .flatten()
                .filter(|l| c.marcadas.contains(&l.id))
                .map(fora_da_regiao)
                .collect();
            let n = juntar_fora(&mut self.ger.lojas, novas);
            if n > 0 {
                self.ger.lojas_alteradas = true;
            }
            self.ger.msg = Some(Ok(if n == 1 {
                "1 loja adicionada; confira a ordem e salve".into()
            } else {
                format!("{n} lojas adicionadas; confira a ordem e salve")
            }));
            self.ger.catalogo_aberto = false;
        } else if fechar || r.should_close() {
            self.ger.catalogo_aberto = false;
        }
    }

    // ---------------------------------------------------------------- avisos
}

/// Depois de tirar lojas do monitoramento: recalcula na hora os produtos cujo menor preco
/// vinha delas e pede a agenda para checar so esses. Devolve o texto do status.
fn recalcular_e_checar(
    b: &mut dados::Banco,
    agenda: &std::sync::mpsc::Sender<crate::agenda::Pedido>,
    feito: String,
) -> String {
    match b.recalcular_sem_lojas() {
        Ok(v) if v.is_empty() => feito,
        Ok(v) => {
            let n = v.len();
            let _ = agenda.send(crate::agenda::Pedido::Checar(v));
            format!(
                "{feito} · {n} {} recalculado{}",
                if n == 1 { "produto" } else { "produtos" },
                if n == 1 { "" } else { "s" }
            )
        }
        Err(e) => format!("{feito} · não foi possível recalcular os produtos: {e}"),
    }
}

impl App {
    /// Confirma e tira a loja da lista (o historico fica).
    pub(in crate::tela) fn janela_remover_loja(&mut self, ctx: &egui::Context, p: &Paleta) {
        let Some((id, nome)) = self.ger.loja_remover.clone() else {
            return;
        };
        let (mut ok, mut fechar) = (false, false);
        let r = egui::Modal::new(egui::Id::unique("remover_loja")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.label(RichText::new(format!("Remover a loja {nome} da lista?")).font(negrito(18.0)));
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "O histórico de preços dela fica guardado. Se ela aparecer de novo na busca \
                     pelo CEP, volta desmarcada.",
                )
                .color(p.fraco),
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ok = ui
                    .button(RichText::new("Remover").color(VERMELHO))
                    .clicked();
                fechar = ui.button("Cancelar").clicked();
            });
        });
        if ok {
            self.ger.loja_remover = None;
            self.ger.lojas.retain(|l| l.loja.market_id != id);
            self.ger.lojas_db.retain(|l| l.loja.market_id != id);
            let agenda = self.agenda.tx.clone();
            self.executar(ctx, move |b| {
                b.remover_loja(&id)?;
                Ok(recalcular_e_checar(b, &agenda, format!("{nome} removida")))
            });
        } else if fechar || r.should_close() {
            self.ger.loja_remover = None;
        }
    }
}
