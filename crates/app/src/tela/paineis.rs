//! Paineis da janela principal: lista de produtos, Historico e Comparar.

use super::*;

impl App {
    pub(super) fn produtos(&mut self, ui: &mut egui::Ui, p: &tema::Paleta) {
        let sub = match &self.info {
            Some(i) => format!(
                "{} em {}{}",
                contar(self.cartoes.len(), "monitorado", "monitorados"),
                contar(i.lojas, "loja", "lojas"),
                if i.tem_local {
                    ""
                } else {
                    ", sem localização"
                }
            ),
            None => contar(self.cartoes.len(), "monitorado", "monitorados"),
        };
        pecas::titulo(ui, p, "Produtos", &sub, |ui| {
            pecas::busca(ui, p, &mut self.busca, "Buscar produto", 200.0);
            egui::ComboBox::from_id_salt("ordem")
                .width(170.0)
                .selected_text(maiuscula(self.ordem.texto()))
                .show_ui(ui, |ui| {
                    for o in Ordem::TODAS {
                        ui.selectable_value(&mut self.ordem, o, maiuscula(o.texto()));
                    }
                });
        });
        if self.cartoes.is_empty() && !self.carregando {
            ui.label(
                RichText::new(
                    "Nenhum produto ainda. Escolha as lojas em Lojas e adicione produtos em \
                     Cadastro (ou importe os dados do script Python com monitor-precos --importar <pasta>).",
                )
                .color(p.fraco),
            );
            return;
        }
        let mut lista = filtrar(&self.cartoes, &self.busca);
        let itens: Vec<(Filtro, String)> = Filtro::TODOS
            .iter()
            .map(|f| {
                let n = lista.iter().filter(|c| f.aceita(c)).count();
                (*f, format!("{} {n}", f.texto()))
            })
            .collect();
        if ui.available_width() >= 640.0 {
            ui.horizontal(|ui| pecas::opcoes(ui, p, &mut self.filtro, &itens));
        } else {
            let atual = itens.iter().find(|i| i.0 == self.filtro);
            egui::ComboBox::from_id_salt("filtro")
                .width(190.0)
                .selected_text(atual.map(|i| i.1.as_str()).unwrap_or(""))
                .show_ui(ui, |ui| {
                    for (f, t) in &itens {
                        ui.selectable_value(&mut self.filtro, *f, t);
                    }
                });
        }
        ui.add_space(6.0);
        lista.retain(|c| self.filtro.aceita(c));
        ordenar(&mut lista, self.ordem);
        if lista.is_empty() && !self.carregando {
            ui.label(RichText::new("Nenhum produto com esse filtro.").color(p.fraco));
            if ui.button("Mostrar todos").clicked() {
                self.filtro = Filtro::Todos;
                self.busca.clear();
            }
            return;
        }
        let fotos = &self.fotos;
        let largura = ui.available_width();
        // a barra de rolagem fica na margem da janela, fora dos cartoes
        let clicado = super::ate_a_borda(ui, 0.0, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| vitrine::grade(ui, &lista, p, fotos, largura))
                .inner
        });
        if let Some(bc) = clicado {
            self.selecionado = Some(bc);
            self.aba = Aba::Historico;
        }
    }

    /// Lista de produtos ao lado do historico: foto, nome e preco de agora.
    fn lista_lateral(&mut self, ui: &mut egui::Ui, p: &tema::Paleta) {
        const ALTURA: f32 = 46.0;
        let w = ui.available_width();
        pecas::busca(ui, p, &mut self.busca, "Filtrar lista", w);
        ui.add_space(4.0);
        let mut lista = filtrar(&self.cartoes, &self.busca);
        ordenar(&mut lista, Ordem::Nome);
        ui.spacing_mut().item_spacing.y = 2.0;
        let mut novo = None;
        egui::ScrollArea::vertical()
            .id_salt("lista_hist")
            .auto_shrink(false)
            .show_rows(ui, ALTURA, lista.len(), |ui, faixa| {
                for c in &lista[faixa] {
                    let sel = self.selecionado.as_deref() == Some(c.barcode.as_str());
                    let (r, resp) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), ALTURA),
                        egui::Sense::click(),
                    );
                    resp.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::Button, true, sel, &c.nome)
                    });
                    if sel {
                        ui.painter().rect_filled(r, 7.0, p.suave);
                    } else if resp.hovered() || resp.has_focus() {
                        ui.painter()
                            .rect_filled(r, 7.0, p.suave.gamma_multiply(0.5));
                    }
                    let f = egui::Rect::from_min_size(
                        r.min + egui::vec2(6.0, 5.0),
                        egui::Vec2::splat(36.0),
                    );
                    pecas::foto(ui, f, self.fotos.get(&c.barcode), &c.nome, 255, p);
                    let x = f.right() + 9.0;
                    let fonte = if sel {
                        negrito(13.5)
                    } else {
                        egui::FontId::proportional(13.5)
                    };
                    let g = pecas::cortado(ui, &c.nome, fonte, p.texto, r.right() - x - 6.0, 1);
                    let cortou = g.elided;
                    ui.painter()
                        .galley(egui::pos2(x, r.top() + 6.0), g, p.texto);
                    let preco = match (c.menor, &c.quando) {
                        (Some(m), _) => format!("R$ {}", nucleo::valores::reais(m)),
                        (None, Some(_)) => modelo::sem_preco_curto(c).into(),
                        (None, None) => "nunca checado".into(),
                    };
                    ui.painter().text(
                        egui::pos2(x, r.bottom() - 6.0),
                        egui::Align2::LEFT_BOTTOM,
                        preco,
                        egui::FontId::proportional(12.5),
                        p.fraco,
                    );
                    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    if resp.clicked() {
                        novo = Some(c.barcode.clone());
                    }
                    if cortou {
                        resp.on_hover_text(&c.nome);
                    }
                }
            });
        if novo.is_some() {
            self.selecionado = novo;
        }
    }

    /// Periodo do grafico (Historico e Comparar).
    fn escolha_periodo(&mut self, ui: &mut egui::Ui, p: &tema::Paleta) {
        let itens = historico::PERIODOS.map(|(d, t)| (d, t.to_string()));
        pecas::opcoes(ui, p, &mut self.periodo, &itens);
    }

    pub(super) fn historico(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: &tema::Paleta) {
        if self.selecionado.is_none() {
            self.selecionado = self.cartoes.first().map(|c| c.barcode.clone());
        }
        let area = ui.available_rect_before_wrap();
        if area.width() < 720.0 {
            // sem espaco para a lista ao lado: escolha numa caixa
            let mut lista: Vec<&Cartao> = self.cartoes.iter().collect();
            ordenar(&mut lista, Ordem::Nome);
            let atual = lista
                .iter()
                .find(|c| self.selecionado.as_ref() == Some(&c.barcode))
                .map(|c| c.nome.clone())
                .unwrap_or_default();
            let mut novo = self.selecionado.clone();
            egui::ComboBox::from_id_salt("produto_hist")
                .width(area.width() - 24.0)
                .truncate()
                .selected_text(atual)
                .show_ui(ui, |ui| {
                    for c in lista {
                        ui.selectable_value(&mut novo, Some(c.barcode.clone()), &c.nome);
                    }
                });
            self.selecionado = novo;
            ui.add_space(6.0);
            self.produto_aberto(ui, ctx, p);
            return;
        }
        const LISTA: f32 = 236.0;
        let esq = egui::Rect::from_min_size(area.min, egui::vec2(LISTA, area.height()));
        let dir = egui::Rect::from_min_max(egui::pos2(esq.right() + 16.0, area.top()), area.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(esq), |ui| {
            pecas::quadro(p).inner_margin(8).show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                self.lista_lateral(ui, p);
            });
        });
        ui.scope_builder(egui::UiBuilder::new().max_rect(dir), |ui| {
            self.produto_aberto(ui, ctx, p)
        });
    }

    /// Foto, nome, preco de agora e os numeros do periodo mostrado no grafico.
    fn cabecalho_produto(
        &self,
        ui: &mut egui::Ui,
        p: &tema::Paleta,
        c: &Cartao,
        serie: &[PontoSerie],
    ) {
        use nucleo::valores::reais;
        let esc = self.escala_escolhida(c);
        let total = ui.available_width();
        let (r, _) = ui.allocate_exact_size(egui::vec2(total, 84.0), egui::Sense::hover());
        let f = egui::Rect::from_min_size(r.min, egui::Vec2::splat(84.0));
        pecas::foto(ui, f, self.fotos.get(&c.barcode), &c.nome, 255, p);
        let precos = || serie.iter().filter_map(|s| s.menor);
        let media =
            nucleo::historico::media_no_tempo(&modelo::instantes(serie), modelo::agora_dias());
        let na_escala = |v: Option<i64>| v.and_then(|v| historico::na_escala(c, v, esc));
        // na mesma escala do grafico: preco ou R$ por medida
        let numeros = match (
            na_escala(precos().min()),
            na_escala(media),
            na_escala(precos().max()),
        ) {
            (Some(lo), Some(md), Some(hi)) if total >= 640.0 => vec![
                ("Menor no período", lo, p.verde),
                ("Média", md, p.texto),
                ("Maior", hi, p.texto),
            ],
            _ => vec![],
        };
        let mut x1 = r.right();
        for (nome, v, cor) in numeros.into_iter().rev() {
            let g1 =
                ui.painter()
                    .layout_no_wrap(nome.into(), egui::FontId::proportional(13.0), p.fraco);
            let g2 = ui.painter().layout_no_wrap(reais(v), negrito(18.0), cor);
            let x = x1 - g1.size().x.max(g2.size().x);
            ui.painter()
                .galley(egui::pos2(x, r.center().y - 20.0), g1, p.fraco);
            ui.painter().galley(egui::pos2(x, r.center().y), g2, cor);
            x1 = x - 24.0;
        }
        let x = f.right() + 16.0;
        let nome = pecas::cortado(ui, &c.nome, negrito(21.0), p.texto, x1 - x, 1);
        ui.painter()
            .galley(egui::pos2(x, r.top() + 4.0), nome, p.texto);
        let y = r.top() + 38.0;
        let Some(m) = c.menor else {
            ui.painter().text(
                egui::pos2(x, y + 8.0),
                egui::Align2::LEFT_TOP,
                modelo::texto_sem_preco(c),
                negrito(16.0),
                p.fraco,
            );
            return;
        };
        let q = pecas::preco(
            ui.painter(),
            egui::pos2(x, y),
            m,
            32.0,
            modelo::menor_do_periodo(c),
            p,
        );
        for (t, cima) in [
            (modelo::texto_unidade(c), true),
            (modelo::texto_lojas(c), false),
        ] {
            let g = pecas::cortado(
                ui,
                &t,
                egui::FontId::proportional(13.5),
                p.fraco,
                x1 - q.right() - 10.0,
                1,
            );
            let y = if cima {
                q.center().y - g.size().y
            } else {
                q.center().y + 1.0
            };
            ui.painter()
                .galley(egui::pos2(q.right() + 10.0, y), g, p.fraco);
        }
    }

    fn produto_aberto(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: &tema::Paleta) {
        let Some(bc) = self.selecionado.clone() else {
            return;
        };
        let Some(c) = self.cartoes.iter().find(|c| c.barcode == bc).cloned() else {
            if !self.carregando {
                ui.label(
                    RichText::new(
                        "Este produto está pausado ou foi removido. Escolha outro na lista ao lado, \
                         ou ligue-o de novo em Cadastro.",
                    )
                    .color(p.fraco),
                );
            }
            return;
        };
        self.pedir_series(ctx, vec![bc.clone()]);
        let serie = self.series.get(&bc).cloned().unwrap_or_default();
        self.cabecalho_produto(ui, p, &c, &serie);
        ui.add_space(6.0);
        self.aviso_exportado(ui, p);
        // grafico e tabelas numa rolagem so, com a barra no extremo direito
        let largura = ui.available_width();
        super::ate_a_borda(ui, 0.0, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(("produto_aberto", c.barcode.clone()))
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.set_max_width(largura);
                    let marcada = self.grafico_do_produto(ui, ctx, p, &c, &serie);
                    self.pedir_lojas(ctx, &bc, marcada);
                    // so mostra quando a resposta e deste produto
                    if let Some(l) = self
                        .lojas_prod
                        .as_ref()
                        .filter(|l| marcada.is_none_or(|m| m == l.checagem))
                    {
                        ui.add_space(6.0);
                        historico::tabela_lojas(ui, &c, l, p);
                    }
                    ui.add_space(6.0);
                    historico::tabela(ui, &c, &serie, self.escala_escolhida(&c), p);
                    ui.add_space(8.0);
                });
        });
    }

    /// Quadro do grafico: periodo, escala, exportar e o grafico. Devolve a checagem do
    /// ponto marcado.
    fn grafico_do_produto(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        p: &tema::Paleta,
        c: &Cartao,
        serie: &[PontoSerie],
    ) -> Option<i64> {
        pecas::quadro(p)
            .inner_margin(egui::Margin::symmetric(14, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                // janela estreita: o periodo fica numa linha e o resto na de baixo
                let estreito = ui.available_width() < 580.0;
                if estreito {
                    self.escolha_periodo(ui, p);
                }
                ui.horizontal(|ui| {
                    if !estreito {
                        self.escolha_periodo(ui, p);
                    }
                    let un = modelo::escala(c).map_or("un", Escala::sigla);
                    let itens = [(false, "Preço".to_string()), (true, format!("R$ por {un}"))];
                    pecas::opcoes(ui, p, &mut self.por_unidade, &itens);
                    if ui
                        .button("Exportar")
                        .on_hover_text("grava o gráfico em .html e os pontos em .csv")
                        .clicked()
                    {
                        self.exportar_produto(ctx, c, serie);
                    }
                });
                let esc = self.escala_escolhida(c);
                let marca = (&mut self.marca, self.periodo);
                let marcada = historico::grafico_produto(ui, c, serie, esc, marca, p);
                let mut t = contar(serie.len(), "checagem no período", "checagens no período");
                if let Some(n) = self.fora_da_base.get(&c.barcode).filter(|n| **n > 0) {
                    t.push_str(&format!(" · {n} em outra unidade não aparecem"));
                }
                ui.label(RichText::new(t).size(12.5).color(p.fraco));
                marcada
            })
            .inner
    }

    /// None = preco da embalagem. Produto sem medida nao tem preco por unidade.
    fn escala_escolhida(&self, c: &Cartao) -> Option<Escala> {
        self.por_unidade
            .then(|| modelo::escala(c).unwrap_or(Escala::base(Unidade::Un)))
    }

    /// Escala comum aos produtos da comparacao.
    fn escala_comparar(&self) -> Option<Escala> {
        Escala::comum(
            self.comparar
                .iter()
                .filter_map(|b| self.cartoes.iter().find(|c| &c.barcode == b))
                .filter_map(modelo::escala),
        )
    }

    fn exportar_produto(&mut self, ctx: &egui::Context, c: &Cartao, serie: &[PontoSerie]) {
        let esc = self.escala_escolhida(c);
        let un = esc.map_or("R$".into(), |e| format!("R$/{}", e.sigla()));
        let s = vec![serie_exportar(c, serie, esc)];
        let alvo = c.alvo.and_then(|a| match esc {
            Some(e) => modelo::por_escala(c, a, e),
            None => Some(a),
        });
        self.exportar(ctx, &c.nome, &un, &s, alvo);
    }

    pub(super) fn comparar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: &tema::Paleta) {
        let un_ref = self
            .comparar
            .first()
            .and_then(|b| self.cartoes.iter().find(|c| &c.barcode == b))
            .and_then(unidade);
        let esc = self.escala_comparar();
        let sub = match esc {
            Some(e) => format!("R$ por {}, até 8 produtos", e.sigla()),
            None => "até 8 produtos da mesma unidade".into(),
        };
        let tem = !self.comparar.is_empty();
        // janela estreita: o periodo vai para uma linha so dele
        let estreita = ui.available_width() < 520.0;
        let (exportar, limpar) = pecas::titulo(ui, p, "Comparar", &sub, |ui| {
            if !estreita {
                self.escolha_periodo(ui, p);
            }
            let exportar = ui
                .add_enabled(tem, egui::Button::new("Exportar"))
                .on_hover_text("grava o gráfico em .html e os pontos em .csv")
                .clicked();
            let limpar = ui
                .add_enabled(tem, egui::Button::new("Limpar"))
                .on_hover_text("tira todos os produtos da comparação")
                .clicked();
            (exportar, limpar)
        });
        if estreita {
            self.escolha_periodo(ui, p);
            ui.add_space(8.0);
        }
        if limpar {
            self.comparar.clear();
            self.marca = None;
            // o titulo e a lista abaixo ja mudam no proximo quadro
            ctx.request_repaint();
            return;
        }
        if exportar {
            let s: Vec<crate::exportar::Serie> = self
                .comparar
                .iter()
                .filter_map(|b| {
                    let c = self.cartoes.iter().find(|c| &c.barcode == b)?;
                    let pts = self.series.get(b).map(Vec::as_slice).unwrap_or(&[]);
                    Some(serie_exportar(c, pts, esc))
                })
                .collect();
            let un = esc.map_or("R$ por unidade".into(), |e| format!("R$/{}", e.sigla()));
            self.exportar(ctx, "Comparação", &un, &s, None);
        }
        self.aviso_exportado(ui, p);
        if tem {
            self.pedir_series(ctx, self.comparar.clone());
        }
        let largura = ui.available_width();
        super::ate_a_borda(ui, 0.0, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("comparar")
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.set_max_width(largura);
                    if tem {
                        self.escolhidos(ui, esc, p);
                        ui.add_space(4.0);
                        pecas::quadro(p)
                            .inner_margin(egui::Margin::symmetric(14, 12))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                let itens: Vec<(&Cartao, &[PontoSerie])> = self
                                    .comparar
                                    .iter()
                                    .filter_map(|b| {
                                        let c = self.cartoes.iter().find(|c| &c.barcode == b)?;
                                        let s = self.series.get(b).map(Vec::as_slice);
                                        Some((c, s.unwrap_or(&[])))
                                    })
                                    .collect();
                                let marca = (&mut self.marca, self.periodo);
                                historico::grafico_comparar(ui, &itens, esc, marca, p);
                            });
                        ui.add_space(8.0);
                    }
                    self.para_adicionar(ui, p, un_ref);
                });
        });
    }

    /// Produtos na comparacao, com a cor da linha de cada um e o x para tirar.
    fn escolhidos(&mut self, ui: &mut egui::Ui, esc: Option<Escala>, p: &tema::Paleta) {
        let mut tirar = None;
        let itens: Vec<(usize, &Cartao)> = self
            .comparar
            .iter()
            .enumerate()
            .filter_map(|(i, b)| Some((i, self.cartoes.iter().find(|c| &c.barcode == b)?)))
            .collect();
        let folga = 12.0;
        let n = ((ui.available_width() + folga) / (250.0 + folga))
            .floor()
            .max(1.0) as usize;
        let n = n.min(itens.len().max(3));
        let w = (ui.available_width() - folga * (n as f32 - 1.0)) / n as f32;
        for linha in itens.chunks(n) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = folga;
                for (i, c) in linha {
                    // a cor segue a posicao entre os que existem, como no grafico
                    let pos = itens.iter().position(|x| x.0 == *i).unwrap_or(0);
                    let cor = historico::cor_da_linha(pos, p);
                    let (r, _) = ui.allocate_exact_size(egui::vec2(w, 60.0), egui::Sense::hover());
                    ui.painter().rect(
                        r,
                        10.0,
                        p.cartao,
                        egui::Stroke::new(1.0, p.borda),
                        egui::StrokeKind::Inside,
                    );
                    ui.painter()
                        .circle_filled(egui::pos2(r.left() + 18.0, r.center().y), 6.0, cor);
                    let f = egui::Rect::from_min_size(
                        r.min + egui::vec2(34.0, 9.0),
                        egui::Vec2::splat(42.0),
                    );
                    pecas::foto(ui, f, self.fotos.get(&c.barcode), &c.nome, 255, p);
                    let x = f.right() + 10.0;
                    let g = pecas::cortado(
                        ui,
                        &c.nome,
                        negrito(14.0),
                        p.texto,
                        r.right() - x - 40.0,
                        1,
                    );
                    ui.painter()
                        .galley(egui::pos2(x, r.top() + 11.0), g, p.texto);
                    let preco = c.menor.zip(esc);
                    let agora = match preco.and_then(|(m, e)| modelo::por_escala(c, m, e)) {
                        Some(v) => format!("agora R$ {}", nucleo::valores::reais(v)),
                        None if c.menor.is_some() => "sem medida cadastrada".into(),
                        None => modelo::sem_preco_curto(c).into(),
                    };
                    ui.painter().text(
                        egui::pos2(x, r.bottom() - 11.0),
                        egui::Align2::LEFT_BOTTOM,
                        agora,
                        egui::FontId::proportional(13.0),
                        p.fraco,
                    );
                    let q = egui::Rect::from_center_size(
                        egui::pos2(r.right() - 20.0, r.center().y),
                        egui::Vec2::splat(26.0),
                    );
                    let b = ui
                        .put(q, egui::Button::new("×").frame(false))
                        .on_hover_text("tirar da comparação");
                    if b.clicked() {
                        tirar = Some(c.barcode.clone());
                    }
                }
            });
        }
        if let Some(bc) = tirar {
            self.comparar.retain(|b| *b != bc);
        }
    }

    /// Produtos que ainda podem entrar na comparacao (mesma unidade do primeiro).
    fn para_adicionar(&mut self, ui: &mut egui::Ui, p: &tema::Paleta, un_ref: Option<Unidade>) {
        if self.comparar.len() >= 8 {
            ui.label(RichText::new("A comparação já tem 8 produtos.").color(p.fraco));
            return;
        }
        ui.horizontal_wrapped(|ui| {
            let t = match un_ref {
                // a lista mistura embalagens pequenas e grandes da mesma grandeza
                Some(Unidade::L) => "Adicionar outro produto em ml ou L",
                Some(Unidade::Kg) => "Adicionar outro produto em g ou kg",
                Some(Unidade::Un) => "Adicionar outro produto por un",
                None => "Escolha os produtos para comparar",
            };
            ui.label(RichText::new(t).font(negrito(16.0)).color(p.texto));
            ui.add_space(8.0);
            pecas::busca(ui, p, &mut self.busca, "Buscar produto", 200.0);
        });
        ui.add_space(4.0);
        let mut lista = filtrar(&self.cartoes, &self.busca);
        ordenar(&mut lista, Ordem::Nome);
        // sem medida nao ha R$ por kg, L ou un para comparar
        let sem_medida = lista.iter().filter(|c| unidade(c).is_none()).count();
        lista.retain(|c| {
            !self.comparar.contains(&c.barcode)
                && unidade(c).is_some()
                && (un_ref.is_none() || unidade(c) == un_ref)
        });
        if sem_medida > 0 {
            ui.label(
                RichText::new(format!(
                    "{} sem medida não aparece{}: informe a medida em Cadastro.",
                    contar(sem_medida, "produto", "produtos"),
                    if sem_medida == 1 { "" } else { "m" }
                ))
                .color(p.fraco),
            );
        }
        if lista.is_empty() {
            ui.label(RichText::new("Nenhum outro produto desta unidade.").color(p.fraco));
            return;
        }
        let folga = 10.0;
        let n = ((ui.available_width() + folga) / (230.0 + folga))
            .floor()
            .max(1.0) as usize;
        let w = (ui.available_width() - folga * (n as f32 - 1.0)) / n as f32;
        let mut novo = None;
        for linha in lista.chunks(n) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = folga;
                for c in linha {
                    let (r, resp) =
                        ui.allocate_exact_size(egui::vec2(w, 46.0), egui::Sense::click());
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    resp.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::Button, true, &c.nome)
                    });
                    let em_cima = resp.hovered() || resp.has_focus();
                    ui.painter().rect(
                        r,
                        8.0,
                        p.cartao,
                        egui::Stroke::new(1.0, if em_cima { p.preco } else { p.borda }),
                        egui::StrokeKind::Inside,
                    );
                    let f = egui::Rect::from_min_size(
                        r.min + egui::vec2(8.0, 6.0),
                        egui::Vec2::splat(34.0),
                    );
                    pecas::foto(ui, f, self.fotos.get(&c.barcode), &c.nome, 255, p);
                    let x = f.right() + 8.0;
                    let g = pecas::cortado(
                        ui,
                        &c.nome,
                        egui::FontId::proportional(13.5),
                        p.texto,
                        r.right() - x - 30.0,
                        1,
                    );
                    let y = r.center().y - g.size().y / 2.0;
                    ui.painter().galley(egui::pos2(x, y), g, p.texto);
                    ui.painter().text(
                        egui::pos2(r.right() - 16.0, r.center().y),
                        egui::Align2::CENTER_CENTER,
                        "+",
                        negrito(18.0),
                        p.preco,
                    );
                    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    if resp.clicked() {
                        novo = Some(c.barcode.clone());
                    }
                    resp.on_hover_text(&c.nome);
                }
            });
        }
        if let Some(bc) = novo {
            self.comparar.push(bc);
        }
    }
}
