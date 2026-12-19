//! Aba Lojas: lojas da regiao pelo CEP, ligar e ordenar.

use super::*;

/// Busca de lojas de fora da regiao, rodada numa thread.
type BuscaFora = Box<dyn FnOnce() -> Result<Vec<LojaGerenciar>, String> + Send>;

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
                 use as setas para a ordem. Lojas que não entregam no seu CEP também são checadas.",
            )
            .color(p.fraco),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label("CEP");
            ui.add(
                egui::TextEdit::singleline(&mut self.ger.cep)
                    .hint_text("00000-000")
                    .desired_width(120.0),
            );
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
        // lojas fora da area de entrega: de outro CEP ou pelo link de um produto
        let mut buscar: Option<BuscaFora> = None;
        ui.horizontal(|ui| {
            ui.label("Outro CEP");
            ui.add(
                egui::TextEdit::singleline(&mut self.ger.cep_fora)
                    .hint_text("00000-000")
                    .desired_width(120.0),
            );
            let pode = !self.ger.buscando_fora && !self.ger.cep_fora.trim().is_empty();
            if ui
                .add_enabled(pode, egui::Button::new("Adicionar lojas"))
                .on_hover_text("acrescenta as lojas de outra região sem trocar o seu CEP")
                .clicked()
            {
                let cep = self.ger.cep_fora.clone();
                buscar = Some(Box::new(move || buscar_lojas_fora(&cep)));
            }
            ui.add_space(12.0);
            ui.label("Link de produto");
            ui.add(
                egui::TextEdit::singleline(&mut self.ger.link_loja)
                    .hint_text("mateusmais.com.br/produtos/…")
                    .desired_width(260.0),
            );
            let pode = !self.ger.buscando_fora && !self.ger.link_loja.trim().is_empty();
            if ui
                .add_enabled(pode, egui::Button::new("Adicionar loja"))
                .on_hover_text("a loja do produto entra na lista, marcada para monitorar")
                .clicked()
            {
                let link = self.ger.link_loja.clone();
                buscar = Some(Box::new(move || buscar_loja_link(&link)));
            }
            if self.ger.buscando_fora {
                ui.spinner();
            }
        });
        if let Some(f) = buscar {
            self.ger.buscando_fora = true;
            let (tx, ctx) = (self.tx.clone(), ctx.clone());
            std::thread::spawn(move || {
                let _ = tx.send(Msg::Ger(MsgG::LojasFora(f())));
                ctx.request_repaint();
            });
        }
        ui.add_space(8.0);
        let n = self.ger.lojas.len();
        let mut mover: Option<(usize, usize)> = None;
        let mut mudou = false;
        egui::ScrollArea::vertical().id_salt("lojas").max_height(ui.available_height() - 50.0).show(ui, |ui| {
            egui::Grid::new("grade_lojas").striped(true).spacing([14.0, 6.0]).show(ui, |ui| {
                for h in ["Ordem", "Monitorar", "Loja", "Distância", "Situação"] {
                    ui.label(RichText::new(h).strong().color(p.fraco));
                }
                ui.end_row();
                for (i, l) in self.ger.lojas.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.add_enabled(i > 0, egui::Button::new("▲").small()).clicked() {
                            mover = Some((i, i - 1));
                        }
                        if ui.add_enabled(i + 1 < n, egui::Button::new("▼").small()).clicked() {
                            mover = Some((i, i + 1));
                        }
                    });
                    mudou |= ui.checkbox(&mut l.loja.ativa, "").changed();
                    ui.label(RichText::new(&l.loja.nome).color(if l.loja.ativa { p.texto } else { p.fraco }));
                    ui.label(
                        RichText::new(l.distancia.map(|d| format!("{:.1} km", d).replace('.', ",")).unwrap_or("—".into()))
                            .color(p.fraco),
                    );
                    if l.disponivel {
                        ui.label(RichText::new("entrega").color(VERDE));
                    } else {
                        ui.label(RichText::new("não entrega").color(VERMELHO)).on_hover_text(
                            "não entrega no seu CEP; se estiver marcada, o preço é checado do mesmo jeito",
                        );
                    }
                    ui.end_row();
                }
            });
            if n == 0 {
                ui.label(RichText::new("nenhuma loja ainda; busque pelo CEP").color(p.fraco));
            }
        });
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
                self.executar(ctx, move |b| {
                    b.salvar_lojas_api(&lista, &ids)?;
                    Ok(format!("lojas salvas: {ativas} monitoradas"))
                });
            }
            if self.ger.lojas_alteradas && ui.button("Desfazer").clicked() {
                self.ger.lojas = self.ger.lojas_db.clone();
                self.ger.lojas_alteradas = false;
            }
            ui.label(RichText::new(format!("{ativas} monitoradas")).color(p.fraco));
        });
    }

    // ---------------------------------------------------------------- avisos
}
