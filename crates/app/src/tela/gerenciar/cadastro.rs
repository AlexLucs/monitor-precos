//! Aba Cadastro: busca, adicionar, editar e remover produtos.

use super::*;
use crate::tela::campo;

/// O que a pessoa pediu numa linha da lista de produtos.
#[derive(Clone, Copy)]
enum Acao {
    Subir,
    Descer,
    Ativar,
    Editar,
    Remover,
}

impl Edicao {
    fn de_candidato(c: Candidato) -> Edicao {
        Edicao {
            novo: true,
            nome: nome_limpo(&c.nome),
            medida: c.medida.as_ref().map(texto_medida).unwrap_or_default(),
            alvo: String::new(),
            intervalo: None,
            ativo: true,
            foto: c.foto,
            por_loja: c.por_loja,
            granel: c.granel,
            barcode: c.barcode,
            erro: None,
        }
    }
}

impl App {
    pub(in crate::tela) fn aba_cadastro(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        p: &Paleta,
    ) {
        ui.label(
            RichText::new("Cadastro de produtos")
                .font(negrito(20.0))
                .color(p.texto),
        );
        ui.label(
            RichText::new(
                "Busque pelo nome ou pelo código de barras para adicionar; edite, pause, mude a \
                 ordem ou remova os que já estão na lista.",
            )
            .color(p.fraco),
        );
        ui.add_space(8.0);
        let ativas: Vec<String> = self
            .ger
            .lojas_db
            .iter()
            .filter(|l| l.loja.ativa)
            .map(|l| l.loja.market_id.clone())
            .collect();
        self.busca_cadastro(ui, ctx, p, &ativas);
        if let Some(c) = self.resultados_busca(ui, p, ativas.len()) {
            self.ger.edicao = Some(Edicao::de_candidato(c));
        }
        if let Some((i, a)) = self.lista_cadastro(ui, p) {
            self.aplicar_acao(ctx, i, a);
        }
        self.janela_edicao(ctx, p);
        self.janela_remocao(ctx, p);
    }

    /// Campo de busca e botao; a busca roda numa thread.
    fn busca_cadastro(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        p: &Paleta,
        ativas: &[String],
    ) {
        ui.horizontal(|ui| {
            let dica = "ex.: coca zero 2l  ou  7894900701517";
            let r = campo::linha(ui, &mut self.ger.termo, dica, 360.0);
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let pode =
                !self.ger.buscando && !self.ger.termo.trim().is_empty() && !ativas.is_empty();
            let clicou = ui
                .add_enabled(
                    pode,
                    egui::Button::new(RichText::new("Buscar").color(Color32::WHITE)).fill(AZUL),
                )
                .clicked();
            if (clicou || enter) && pode {
                self.ger.buscando = true;
                self.ger.pedido_busca += 1;
                let (id, termo, tx, ctx) = (
                    self.ger.pedido_busca,
                    self.ger.termo.clone(),
                    self.tx.clone(),
                    ctx.clone(),
                );
                let lojas = ativas.to_vec();
                std::thread::spawn(move || {
                    let c = Cliente::novo(API_BASE);
                    let b = buscar_candidatos(&c, &termo, &lojas, Instant::now() + PRAZO_BUSCA);
                    let _ = tx.send(Msg::Ger(MsgG::Busca(id, b)));
                    ctx.request_repaint();
                });
            }
            if self.ger.buscando {
                ui.spinner();
                ui.label(
                    RichText::new(format!("buscando em {} lojas…", ativas.len())).color(p.fraco),
                );
            }
            if ativas.is_empty() {
                ui.label(RichText::new("escolha as lojas na aba Lojas primeiro").color(p.fraco));
            }
        });
    }

    /// Resultado da busca; devolve o produto escolhido.
    fn resultados_busca(&self, ui: &mut egui::Ui, p: &Paleta, ativas: usize) -> Option<Candidato> {
        let mut escolhido: Option<Candidato> = None;
        if let Some(b) = &self.ger.busca {
            ui.add_space(6.0);
            let ja: Vec<&str> = self
                .ger
                .produtos
                .iter()
                .map(|p| p.produto.barcode.as_str())
                .collect();
            let resumo = format!(
                "{} resultados{}{}",
                b.total,
                if b.total > b.candidatos.len() {
                    format!(" (mostrando {})", b.candidatos.len())
                } else {
                    String::new()
                },
                if b.sem_resposta > 0 {
                    format!(" · {} lojas sem resposta", b.sem_resposta)
                } else {
                    String::new()
                }
            );
            ui.label(RichText::new(resumo).color(p.fraco));
            egui::Frame::new()
                .fill(p.cartao)
                .stroke(egui::Stroke::new(1.0, p.borda))
                .corner_radius(8)
                .inner_margin(8)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("candidatos")
                        .max_height(220.0)
                        .show(ui, |ui| {
                            egui::Grid::new("grade_cand")
                                .striped(true)
                                .spacing([14.0, 6.0])
                                .show(ui, |ui| {
                                    for c in &b.candidatos {
                                        ui.label(RichText::new(&c.nome).color(p.texto));
                                        ui.label(
                                            RichText::new(
                                                c.medida.as_ref().map(texto_medida).unwrap_or_else(
                                                    || {
                                                        if c.granel {
                                                            "granel".into()
                                                        } else {
                                                            "—".into()
                                                        }
                                                    },
                                                ),
                                            )
                                            .color(p.fraco),
                                        );
                                        let f = faixa(&c.precos);
                                        ui.label(
                                            RichText::new(if c.granel {
                                                format!("{f}/kg")
                                            } else {
                                                f
                                            })
                                            .color(p.preco),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "em {} de {} lojas",
                                                c.lojas.len(),
                                                ativas
                                            ))
                                            .color(p.fraco),
                                        );
                                        ui.label(
                                            RichText::new(&c.barcode).size(12.0).color(p.fraco),
                                        );
                                        if ja.contains(&c.barcode.as_str()) {
                                            ui.label(RichText::new("já na lista").color(p.fraco));
                                        } else if ui.button("Escolher").clicked() {
                                            escolhido = Some(c.clone());
                                        }
                                        ui.end_row();
                                    }
                                });
                            if b.candidatos.is_empty() {
                                ui.label(
                                    RichText::new("nada encontrado nas lojas ativas")
                                        .color(p.fraco),
                                );
                            }
                        });
                });
        }
        escolhido
    }

    /// Produtos ja cadastrados; devolve a linha e o que foi pedido nela.
    fn lista_cadastro(&self, ui: &mut egui::Ui, p: &Paleta) -> Option<(usize, Acao)> {
        ui.add_space(12.0);
        ui.label(
            RichText::new(format!("Na lista ({})", self.ger.produtos.len()))
                .font(negrito(16.0))
                .color(p.texto),
        );
        ui.add_space(4.0);
        let n = self.ger.produtos.len();
        let mut acao: Option<(usize, Acao)> = None;
        // largura toda, barra de rolagem no extremo direito (como na aba Lojas)
        crate::tela::ate_a_borda(ui, 0.0, |ui| {
            use egui_extras::{Column, TableBuilder};
            let altura = ui.available_height();
            TableBuilder::new(ui)
                .id_salt("grade_cad")
                .striped(true)
                .max_scroll_height(altura)
                .min_scrolled_height(0.0)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::auto().at_least(80.0))
                .column(Column::auto().at_least(50.0))
                .column(Column::remainder().at_least(200.0).clip(true))
                .column(Column::auto().at_least(90.0))
                .column(Column::auto().at_least(90.0))
                .column(Column::auto().at_least(90.0))
                .column(Column::auto().at_least(90.0))
                .column(Column::auto().at_least(170.0))
                .column(Column::exact(crate::tela::FOLGA_BARRA))
                .header(24.0, |mut h| {
                    for t in [
                        "Ordem",
                        "Ativo",
                        "Produto",
                        "Medida",
                        "Alvo",
                        "Intervalo",
                        "Checagens",
                        "",
                        "",
                    ] {
                        h.col(|ui| {
                            ui.label(RichText::new(t).strong().color(p.fraco));
                        });
                    }
                })
                .body(|mut corpo| {
                    for (i, g) in self.ger.produtos.iter().enumerate() {
                        corpo.row(32.0, |mut r| {
                            r.col(|ui| {
                                if ui
                                    .add_enabled(i > 0, egui::Button::new("▲").small())
                                    .on_hover_text("subir")
                                    .clicked()
                                {
                                    acao = Some((i, Acao::Subir));
                                }
                                if ui
                                    .add_enabled(i + 1 < n, egui::Button::new("▼").small())
                                    .on_hover_text("descer")
                                    .clicked()
                                {
                                    acao = Some((i, Acao::Descer));
                                }
                            });
                            r.col(|ui| {
                                let mut ativo = g.produto.ativo;
                                if ui
                                    .checkbox(&mut ativo, "")
                                    .on_hover_text("desmarque para pausar")
                                    .changed()
                                {
                                    acao = Some((i, Acao::Ativar));
                                }
                            });
                            let cor = if g.produto.ativo { p.texto } else { p.fraco };
                            r.col(|ui| {
                                ui.label(RichText::new(&g.produto.nome).color(cor));
                            });
                            let fraco = |ui: &mut egui::Ui, t: String| {
                                ui.label(RichText::new(t).color(p.fraco));
                            };
                            r.col(|ui| {
                                fraco(
                                    ui,
                                    g.produto
                                        .medida
                                        .as_ref()
                                        .map(texto_medida)
                                        .unwrap_or("—".into()),
                                )
                            });
                            r.col(|ui| {
                                fraco(
                                    ui,
                                    g.produto
                                        .alvo
                                        .map(|a| format!("R$ {}", reais(a)))
                                        .unwrap_or("—".into()),
                                )
                            });
                            r.col(|ui| {
                                fraco(
                                    ui,
                                    g.intervalo_min
                                        .map(texto_intervalo)
                                        .unwrap_or("geral".into()),
                                )
                            });
                            r.col(|ui| fraco(ui, g.checagens.to_string()));
                            r.col(|ui| {
                                if ui.button("Editar").clicked() {
                                    acao = Some((i, Acao::Editar));
                                }
                                if ui
                                    .button(RichText::new("Remover").color(VERMELHO))
                                    .clicked()
                                {
                                    acao = Some((i, Acao::Remover));
                                }
                            });
                            r.col(|_| {});
                        });
                    }
                });
            if n == 0 {
                ui.label(RichText::new("nenhum produto ainda").color(p.fraco));
            }
        });
        acao
    }

    fn aplicar_acao(&mut self, ctx: &egui::Context, i: usize, a: Acao) {
        if let Some(g) = self.ger.produtos.get(i).cloned() {
            let bc = g.produto.barcode.clone();
            match a {
                Acao::Subir | Acao::Descer => {
                    let d = if matches!(a, Acao::Subir) { -1 } else { 1 };
                    self.executar(ctx, move |b| b.mover_produto(&bc, d).map(|_| String::new()));
                }
                Acao::Ativar => {
                    let mut pr = g.produto.clone();
                    pr.ativo = !pr.ativo;
                    let iv = g.intervalo_min;
                    self.executar(ctx, move |b| {
                        b.editar_produto(&pr, iv)?;
                        Ok(format!(
                            "{} {}",
                            pr.nome,
                            if pr.ativo { "ativado" } else { "pausado" }
                        ))
                    });
                }
                Acao::Editar => {
                    self.ger.edicao = Some(Edicao {
                        novo: false,
                        barcode: bc,
                        nome: g.produto.nome.clone(),
                        medida: g
                            .produto
                            .medida
                            .as_ref()
                            .map(texto_medida)
                            .unwrap_or_default(),
                        alvo: g.produto.alvo.map(texto_preco).unwrap_or_default(),
                        intervalo: g.intervalo_min.map(Tempo::de_min),
                        ativo: g.produto.ativo,
                        foto: None,
                        por_loja: vec![],
                        granel: false,
                        erro: None,
                    });
                }
                Acao::Remover => {
                    self.ger.remocao = Some(Remocao {
                        barcode: bc,
                        nome: g.produto.nome.clone(),
                        // o padrao guarda o historico: apagar e escolha da pessoa
                        apagar: false,
                    });
                }
            }
        }
    }

    pub(in crate::tela) fn janela_edicao(&mut self, ctx: &egui::Context, p: &Paleta) {
        let Some(e) = &mut self.ger.edicao else {
            return;
        };
        let lojas = e.por_loja.clone();
        let nomes: Vec<String> = lojas
            .iter()
            .map(|(id, _)| {
                self.ger
                    .lojas_db
                    .iter()
                    .find(|l| &l.loja.market_id == id)
                    .map(|l| l.loja.nome.clone())
                    .unwrap_or_else(|| id.chars().take(8).collect())
            })
            .collect();
        let mut salvar = false;
        let mut fechar = false;
        let r = egui::Modal::new(egui::Id::unique("edicao")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.label(
                RichText::new(if e.novo {
                    "Adicionar produto"
                } else {
                    "Editar produto"
                })
                .font(negrito(18.0)),
            );
            ui.label(
                RichText::new(format!("código de barras {}", e.barcode))
                    .size(12.0)
                    .color(p.fraco),
            );
            ui.add_space(8.0);
            egui::Grid::new("form")
                .num_columns(2)
                .spacing([10.0, 8.0])
                .show(ui, |ui| {
                    ui.label("Nome");
                    campo::linha(ui, &mut e.nome, "", 320.0);
                    ui.end_row();
                    ui.label("Medida");
                    campo::linha(ui, &mut e.medida, "ex.: 2 L, 500 g, 12 un", 160.0);
                    ui.end_row();
                    ui.label("Alvo (R$)");
                    campo::linha(ui, &mut e.alvo, "opcional, ex.: 7,99", 160.0);
                    ui.end_row();
                    ui.label("Intervalo");
                    ui.horizontal(|ui| {
                        let mut proprio = e.intervalo.is_some();
                        if ui.checkbox(&mut proprio, "próprio").changed() {
                            e.intervalo = proprio.then(|| Tempo::de_min(INTERVALO_PADRAO));
                        }
                        match &mut e.intervalo {
                            Some(t) => campo_tempo(ui, "iv_produto", t),
                            None => {
                                ui.label(RichText::new("usa o intervalo geral").color(p.fraco));
                            }
                        }
                    });
                    ui.end_row();
                    ui.label("Ativo");
                    ui.checkbox(&mut e.ativo, "checar este produto");
                    ui.end_row();
                });
            if !lojas.is_empty() {
                ui.add_space(8.0);
                ui.label(RichText::new("Preço agora em cada loja").strong());
                for ((_, pr), nome) in lojas.iter().zip(&nomes) {
                    let t = match pr {
                        Some(v) if e.granel => format!("R$ {}/kg", reais(*v)),
                        Some(v) => format!("R$ {}", reais(*v)),
                        None => "sem estoque".into(),
                    };
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(nome).color(p.fraco));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(t).color(if pr.is_some() {
                                p.preco
                            } else {
                                p.fraco
                            }));
                        });
                    });
                }
            }
            if let Some(err) = &e.erro {
                ui.add_space(6.0);
                ui.label(RichText::new(err).color(VERMELHO));
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(if e.novo { "Adicionar" } else { "Salvar" })
                                .color(Color32::WHITE),
                        )
                        .fill(AZUL),
                    )
                    .clicked()
                {
                    salvar = true;
                }
                if ui.button("Cancelar").clicked() {
                    fechar = true;
                }
            });
        });
        if r.should_close() {
            fechar = true;
        }
        if salvar {
            let lido = (|| -> Result<(ProdutoDb, Option<i64>), String> {
                let nome = e.nome.trim().to_string();
                if nome.is_empty() {
                    return Err("o nome não pode ficar vazio".into());
                }
                let intervalo = e
                    .intervalo
                    .map(|t| validar_intervalo(t.minutos()))
                    .transpose()?;
                Ok((
                    ProdutoDb {
                        barcode: e.barcode.clone(),
                        nome,
                        medida: ler_medida(&e.medida)?,
                        alvo: ler_preco(&e.alvo)?,
                        ativo: e.ativo,
                    },
                    intervalo,
                ))
            })();
            match lido {
                Err(err) => e.erro = Some(err),
                Ok((pr, iv)) => {
                    let (novo, foto) = (e.novo, e.foto.clone());
                    self.ger.edicao = None;
                    self.ger.busca = None;
                    self.executar(ctx, move |b| {
                        if novo {
                            b.adicionar_produto(&pr, foto.as_deref())?;
                        }
                        b.editar_produto(&pr, iv)?;
                        Ok(format!(
                            "{} {}",
                            pr.nome,
                            if novo { "adicionado" } else { "salvo" }
                        ))
                    });
                    return;
                }
            }
        }
        if fechar {
            self.ger.edicao = None;
        }
    }

    pub(in crate::tela) fn janela_remocao(&mut self, ctx: &egui::Context, p: &Paleta) {
        let Some(rm) = &mut self.ger.remocao else {
            return;
        };
        let (mut confirmar, mut fechar) = (false, false);
        let r = egui::Modal::new(egui::Id::unique("remocao")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.label(RichText::new(format!("Remover {}?", rm.nome)).font(negrito(18.0)));
            ui.add_space(6.0);
            ui.checkbox(
                &mut rm.apagar,
                "Apagar também o histórico de preços deste produto",
            );
            ui.label(
                RichText::new(if rm.apagar {
                    "O histórico sai do app. Antes, uma cópia do banco vai para a pasta copias \
                     (aba Sobre) e fica lá por 30 dias."
                } else {
                    "O histórico fica guardado e volta se você adicionar o produto de novo."
                })
                .color(p.fraco),
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                confirmar = ui
                    .button(RichText::new("Remover").color(VERMELHO))
                    .clicked();
                fechar = ui.button("Cancelar").clicked();
            });
        });
        if confirmar {
            let (bc, nome, apagar) = (rm.barcode.clone(), rm.nome.clone(), rm.apagar);
            self.ger.remocao = None;
            self.executar(ctx, move |b| {
                b.remover_produto(&bc, apagar)?;
                Ok(format!("{nome} removido"))
            });
        } else if fechar || r.should_close() {
            self.ger.remocao = None;
        }
    }
}
