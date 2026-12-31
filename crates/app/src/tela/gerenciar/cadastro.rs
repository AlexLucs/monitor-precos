//! Aba Cadastro: busca, adicionar, editar e remover produtos.

use super::*;
use crate::tela::campo;
use crate::tela::pecas::{self, Icone};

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
            unidade_alvo: if c.granel {
                "/kg".into()
            } else {
                String::new()
            },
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
        let sub = contar(
            self.ger.produtos.len(),
            "produto na lista",
            "produtos na lista",
        );
        pecas::titulo(ui, p, "Cadastro", &sub, |_| {});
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
        ui.label(RichText::new("Adicionar pelo nome ou código de barras").color(p.fraco));
        ui.horizontal(|ui| {
            let dica = "ex.: coca zero 2l  ou  7894900701517";
            let w = (ui.available_width() - 130.0).clamp(160.0, 420.0);
            let r = pecas::busca(ui, p, &mut self.ger.termo, dica, w);
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let pode =
                !self.ger.buscando && !self.ger.termo.trim().is_empty() && !ativas.is_empty();
            let clicou = ui.add_enabled(pode, pecas::principal("Buscar")).clicked();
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
                    RichText::new(format!(
                        "buscando em {}…",
                        contar(ativas.len(), "loja", "lojas")
                    ))
                    .color(p.fraco),
                );
            }
            if ativas.is_empty() {
                ui.label(RichText::new("escolha as lojas em Lojas primeiro").color(p.fraco));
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
                "{}{}{}",
                contar(b.total, "resultado", "resultados"),
                if b.total > b.candidatos.len() {
                    format!(" (mostrando {})", b.candidatos.len())
                } else {
                    String::new()
                },
                if b.sem_resposta > 0 {
                    format!(
                        " · {} sem resposta",
                        contar(b.sem_resposta, "loja", "lojas")
                    )
                } else {
                    String::new()
                }
            );
            ui.label(RichText::new(resumo).color(p.fraco));
            pecas::quadro(p).inner_margin(10).show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::both()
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
                                        RichText::new(if c.granel { format!("{f}/kg") } else { f })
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
                                    ui.label(RichText::new(&c.barcode).size(12.0).color(p.fraco));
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
                                RichText::new("nada encontrado nas lojas ativas").color(p.fraco),
                            );
                        }
                    });
            });
        }
        escolhido
    }

    /// Produtos ja cadastrados; devolve a linha e o que foi pedido nela.
    fn lista_cadastro(&self, ui: &mut egui::Ui, p: &Paleta) -> Option<(usize, Acao)> {
        ui.add_space(10.0);
        let n = self.ger.produtos.len();
        if n == 0 {
            ui.label(
                RichText::new("Nenhum produto ainda. Busque acima para adicionar o primeiro.")
                    .color(p.fraco),
            );
            return None;
        }
        let mut acao: Option<(usize, Acao)> = None;
        let folga = 24.0;
        pecas::quadro(p)
            .inner_margin(egui::Margin::symmetric(12, 6))
            .show(ui, |ui| {
                use egui_extras::{Column, TableBuilder};
                ui.spacing_mut().item_spacing.x = 8.0;
                let total = ui.available_width();
                // em janela estreita saem primeiro as colunas menos usadas
                let (ver_checagens, ver_intervalo, ver_medida) =
                    (total >= 860.0, total >= 740.0, total >= 620.0);
                let ver_alvo = total >= 480.0;
                let altura = ui.available_height() - 40.0;
                let mut t = TableBuilder::new(ui)
                    .id_salt(("grade_cad", ver_checagens, ver_intervalo, ver_medida))
                    .auto_shrink([false, true])
                    .max_scroll_height(altura.max(80.0))
                    .min_scrolled_height(0.0)
                    .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                    .column(Column::exact(60.0))
                    .column(Column::exact(46.0))
                    .column(Column::remainder().at_least(120.0).clip(true));
                let mut titulos = vec!["Ordem", "Ativo", "Produto"];
                for (ver, nome, w) in [
                    (ver_medida, "Medida", 80.0),
                    (ver_alvo, "Alvo", 92.0),
                    (ver_intervalo, "Intervalo", 90.0),
                    (ver_checagens, "Checagens", 84.0),
                ] {
                    if ver {
                        titulos.push(nome);
                        t = t.column(Column::exact(w));
                    }
                }
                titulos.push("");
                t.column(Column::exact(62.0 + folga))
                    .header(28.0, |mut h| {
                        for t in titulos {
                            h.col(|ui| {
                                ui.label(RichText::new(t).size(12.5).color(p.fraco));
                            });
                        }
                    })
                    .body(|corpo| {
                        corpo.rows(48.0, n, |mut r| {
                            let i = r.index();
                            let g = &self.ger.produtos[i];
                            r.col(|ui| {
                                pecas::divisa_celula(ui, p);
                                ui.spacing_mut().item_spacing.x = 2.0;
                                if pecas::botao_icone(ui, p, Icone::Subir, "subir", i > 0).clicked()
                                {
                                    acao = Some((i, Acao::Subir));
                                }
                                if pecas::botao_icone(ui, p, Icone::Descer, "descer", i + 1 < n)
                                    .clicked()
                                {
                                    acao = Some((i, Acao::Descer));
                                }
                            });
                            r.col(|ui| {
                                pecas::divisa_celula(ui, p);
                                let mut ativo = g.produto.ativo;
                                if pecas::chave(
                                    ui,
                                    &mut ativo,
                                    &format!("checar {}", g.produto.nome),
                                )
                                .on_hover_text("desligue para pausar")
                                .changed()
                                {
                                    acao = Some((i, Acao::Ativar));
                                }
                            });
                            r.col(|ui| {
                                pecas::divisa_celula(ui, p);
                                let nome = &g.produto.nome;
                                pecas::foto_linha(
                                    ui,
                                    &self.fotos,
                                    &g.produto.barcode,
                                    nome,
                                    36.0,
                                    p,
                                );
                                let cor = if g.produto.ativo { p.texto } else { p.fraco };
                                ui.add(egui::Label::new(RichText::new(nome).color(cor)).truncate());
                            });
                            let mut fraco = |t: String| {
                                r.col(|ui| {
                                    pecas::divisa_celula(ui, p);
                                    ui.label(RichText::new(t).color(p.fraco));
                                });
                            };
                            if ver_medida {
                                let m = g.produto.medida.as_ref().map(texto_medida);
                                fraco(m.unwrap_or("—".into()));
                            }
                            let alvo = g.produto.alvo.map(|a| {
                                let un = self.unidade_do_alvo(&g.produto.barcode);
                                format!("R$ {}{un}", reais(a))
                            });
                            if ver_alvo {
                                fraco(alvo.unwrap_or("—".into()));
                            }
                            if ver_intervalo {
                                let iv = g.intervalo_min.map(texto_intervalo);
                                fraco(iv.unwrap_or("geral".into()));
                            }
                            if ver_checagens {
                                fraco(g.checagens.to_string());
                            }
                            r.col(|ui| {
                                pecas::divisa_celula(ui, p);
                                if pecas::botao_icone(ui, p, Icone::Editar, "editar", true)
                                    .clicked()
                                {
                                    acao = Some((i, Acao::Editar));
                                }
                                if pecas::botao_icone(ui, p, Icone::Remover, "remover", true)
                                    .clicked()
                                {
                                    acao = Some((i, Acao::Remover));
                                }
                            });
                        });
                    });
            });
        acao
    }

    /// "/kg" quando o preco do produto e comparado por medida (granel, ou medidas diferentes
    /// entre as lojas): o alvo vale na mesma unidade. Vazio = preco da embalagem.
    fn unidade_do_alvo(&self, barcode: &str) -> String {
        self.cartoes
            .iter()
            .find(|c| c.barcode == barcode && c.granel)
            .and_then(crate::tela::modelo::unidade)
            .map(|u| format!("/{}", u.sigla()))
            .unwrap_or_default()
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
                        unidade_alvo: self.unidade_do_alvo(&g.produto.barcode),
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
        let r = pecas::janela(ctx, "edicao").show(ctx, |ui| {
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
                    ui.label(format!("Alvo (R${})", e.unidade_alvo));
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
                    ui.horizontal(|ui| {
                        pecas::chave(ui, &mut e.ativo, "ativo");
                        ui.label(RichText::new("checar este produto").color(p.fraco));
                    });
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
                ui.label(RichText::new(err).color(p.vermelho));
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui
                    .add(pecas::principal(if e.novo {
                        "Adicionar"
                    } else {
                        "Salvar"
                    }))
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
        let r = pecas::janela(ctx, "remocao").show(ctx, |ui| {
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
                     (tela Sobre) e fica lá por 30 dias."
                } else {
                    "O histórico fica guardado e volta se você adicionar o produto de novo."
                })
                .color(p.fraco),
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                confirmar = ui.add(pecas::perigo("Remover")).clicked();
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
