//! Aba Ajustes: tema, tempos, avisos, som, inicio com o Windows e atualizacoes.

use super::*;

/// Maximo de repeticoes de um aviso e tempo entre elas (5 min a 1 dia).
const REPETIR_MAX: i64 = 10;
const REPETIR_FAIXA: std::ops::RangeInclusive<i64> = 5..=1440;

impl App {
    /// Estado da pausa (a mesma da bandeja) e como pausar ou religar.
    pub(in crate::tela) fn linha_pausa(&mut self, ui: &mut egui::Ui) {
        let agora = chrono::Local::now().timestamp();
        let ate = crate::sistema::PAUSA_ATE.load(std::sync::atomic::Ordering::SeqCst);
        let pausado = crate::sistema::pausado(agora);
        let mut novo: Option<i64> = None;
        ui.horizontal(|ui| {
            if pausado {
                ui.label(
                    RichText::new(format!("avisos {}", crate::agenda::texto_pausa(ate)))
                        .color(super::super::tema::LARANJA),
                );
                if ui.button("Ligar avisos").clicked() {
                    novo = Some(0);
                }
                if ate != i64::MAX {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_secs(30));
                }
            } else {
                ui.label("pausar por");
                for (h, t) in crate::sistema::PAUSAS {
                    if ui.button(t).clicked() {
                        novo = Some(h.map_or(i64::MAX, |h| agora + h * 3600));
                    }
                }
            }
        });
        if let Some(n) = novo {
            crate::agenda::definir_pausa(&self.banco, n);
            self.pausado_ate = n;
            if let Some(b) = &self.bandeja {
                b.atualizar();
            }
        }
    }

    fn pasta_sons(&self) -> std::path::PathBuf {
        self.banco
            .parent()
            .map(|d| d.join(crate::som::PASTA))
            .unwrap_or_else(|| std::path::PathBuf::from(crate::som::PASTA))
    }

    /// Escolha do alerta sonoro: desligado, beep do Windows ou um som guardado na
    /// pasta dos dados (copia feita ao adicionar), com volume.
    pub(in crate::tela) fn linha_som(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        use crate::som::{EXTENSOES, META_VOLUME, Som};
        let atual = crate::som::atual();
        let pasta = self.pasta_sons();
        let sons = self
            .disco
            .dados
            .as_ref()
            .map(|d| d.sons.clone())
            .unwrap_or_default();
        let mut novo: Option<Som> = None;
        ui.horizontal(|ui| {
            let texto = match &atual {
                Som::Desligado => "desligado".to_string(),
                Som::Beep => "beep do Windows".to_string(),
                Som::Arquivo(p) => p
                    .file_stem()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| p.display().to_string()),
            };
            egui::ComboBox::from_id_salt("som")
                .selected_text(texto)
                .width(220.0)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(atual == Som::Desligado, "desligado")
                        .clicked()
                    {
                        novo = Some(Som::Desligado);
                    }
                    if ui
                        .selectable_label(atual == Som::Beep, "beep do Windows")
                        .clicked()
                    {
                        novo = Some(Som::Beep);
                    }
                    if !sons.is_empty() {
                        ui.separator();
                    }
                    for (nome, arq) in &sons {
                        ui.horizontal(|ui| {
                            let escolhido = atual == Som::Arquivo(arq.clone());
                            if ui
                                .add(
                                    egui::Button::selectable(escolhido, nome.as_str())
                                        .min_size(egui::vec2(150.0, 0.0)),
                                )
                                .clicked()
                            {
                                novo = Some(Som::Arquivo(arq.clone()));
                            }
                            if ui.small_button("▶").on_hover_text("ouvir").clicked() {
                                crate::som::tocar(&Som::Arquivo(arq.clone()));
                            }
                            if ui
                                .small_button(RichText::new("×").color(VERMELHO))
                                .on_hover_text("remover este som")
                                .clicked()
                            {
                                self.ger.som_apagar = Some((nome.clone(), arq.clone()));
                            }
                        });
                    }
                    ui.separator();
                    if ui.selectable_label(false, "adicionar som…").clicked() {
                        let filtro = EXTENSOES
                            .iter()
                            .map(|e| format!("*.{e}"))
                            .collect::<Vec<_>>()
                            .join(";");
                        if let Some(p) = crate::sistema::escolher_arquivo(
                            self.janela,
                            false,
                            "Som do alerta",
                            &[("Áudio (wav, mp3, ogg, flac)", &filtro)],
                            "",
                            None,
                        ) {
                            let nome = p
                                .file_stem()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_default();
                            self.ger.som_novo = Some(super::SomNovo {
                                origem: p,
                                nome,
                                erro: None,
                                copiando: false,
                            });
                        }
                    }
                });
            if ui
                .add_enabled(atual != Som::Desligado, egui::Button::new("▶ Testar"))
                .clicked()
            {
                crate::som::tocar(&atual);
            }
            ui.add_space(12.0);
            ui.label("Volume");
            let mut v = crate::som::volume();
            // numero com largura fixa: "50%" e "100%" ocupam o mesmo espaco
            let r = ui
                .scope(|ui| {
                    ui.spacing_mut().interact_size.x = 62.0;
                    ui.add_enabled(
                        atual != Som::Desligado,
                        egui::Slider::new(&mut v, 0..=100).suffix("%"),
                    )
                })
                .inner;
            if r.changed() {
                crate::som::definir_volume(v);
            }
            // grava ao soltar (ou a cada passo pelo teclado)
            if r.drag_stopped() || (r.changed() && !r.dragged()) {
                let t = crate::som::volume().to_string();
                self.executar(ctx, move |b| {
                    gravar_ajuste(b, META_VOLUME, &t).map(|_| "ajustes salvos".to_string())
                });
            }
        });
        if let Some(s) = novo
            && s != atual
        {
            self.gravar_som(ctx, s);
        }
        self.janela_som_novo(ctx, &pasta);
        self.janela_som_apagar(ctx, &pasta);
    }

    pub(super) fn gravar_som(&mut self, ctx: &egui::Context, s: crate::som::Som) {
        let v = s.gravar();
        crate::som::definir(s);
        self.executar(ctx, move |b| {
            gravar_ajuste(b, crate::som::META_SOM, &v).map(|_| "ajustes salvos".to_string())
        });
    }

    /// Pede o nome do som escolhido e copia para a pasta dos sons.
    fn janela_som_novo(&mut self, ctx: &egui::Context, pasta: &std::path::Path) {
        let Some(sn) = &mut self.ger.som_novo else {
            return;
        };
        let (mut ok, mut fechar) = (false, false);
        let r = egui::Modal::new(egui::Id::unique("som_novo")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.label(RichText::new("Nome do som").font(negrito(18.0)));
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!(
                    "Uma cópia de {} fica na pasta dos dados; o original não muda.",
                    sn.origem
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default()
                ))
                .color(ui.visuals().weak_text_color()),
            );
            ui.add_space(6.0);
            let t = crate::tela::campo::linha(ui, &mut sn.nome, "ex.: Sino", f32::INFINITY);
            if !t.has_focus() && sn.erro.is_none() && ui.memory(|m| m.focused().is_none()) {
                t.request_focus();
            }
            if t.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                ok = true;
            }
            if let Some(e) = &sn.erro {
                ui.label(RichText::new(e).color(VERMELHO));
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ok |= ui
                    .add(
                        egui::Button::new(RichText::new("Adicionar").color(Color32::WHITE))
                            .fill(AZUL),
                    )
                    .clicked();
                fechar = ui.button("Cancelar").clicked();
                if sn.copiando {
                    ui.spinner();
                }
            });
        });
        if ok && !sn.copiando {
            // o arquivo pode ser grande ou estar na rede: copia fora da tela
            sn.copiando = true;
            sn.erro = None;
            let (pasta, origem, nome) = (pasta.to_path_buf(), sn.origem.clone(), sn.nome.clone());
            let (tx, ctx) = (self.tx.clone(), ctx.clone());
            std::thread::spawn(move || {
                let r = crate::som::copiar(&pasta, &origem, &nome);
                let _ = tx.send(Msg::Ger(MsgG::SomCopiado(origem, r)));
                ctx.request_repaint();
            });
        } else if fechar || r.should_close() {
            self.ger.som_novo = None;
        }
    }

    /// Confirma e apaga a copia do som.
    fn janela_som_apagar(&mut self, ctx: &egui::Context, pasta: &std::path::Path) {
        let Some((nome, arq)) = self.ger.som_apagar.clone() else {
            return;
        };
        let (mut ok, mut fechar) = (false, false);
        let r = egui::Modal::new(egui::Id::unique("som_apagar")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new(format!("Remover o som \"{nome}\"?")).font(negrito(18.0)));
            ui.add_space(4.0);
            ui.label("A cópia é apagada da pasta dos dados. O arquivo original não muda.");
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ok = ui
                    .button(RichText::new("Remover").color(VERMELHO))
                    .clicked();
                fechar = ui.button("Cancelar").clicked();
            });
        });
        if ok {
            self.ger.som_apagar = None;
            match crate::som::remover(pasta, &arq) {
                Ok(()) => {
                    if crate::som::atual() == crate::som::Som::Arquivo(arq) {
                        self.gravar_som(ctx, crate::som::Som::Beep);
                    }
                    self.disco.reler();
                    self.status = format!("som \"{nome}\" removido");
                }
                Err(e) => self.ger.erro_ajustes = Some(e),
            }
        } else if fechar || r.should_close() {
            self.ger.som_apagar = None;
        }
    }

    pub(in crate::tela) fn aba_ajustes(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        p: &Paleta,
    ) {
        egui::ScrollArea::vertical()
            .id_salt("ajustes_rolagem")
            .auto_shrink(false)
            .show(ui, |ui| self.ajustes_conteudo(ui, ctx, p));
    }

    pub(in crate::tela) fn ajustes_conteudo(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        p: &Paleta,
    ) {
        ui.label(RichText::new("Ajustes").font(negrito(20.0)).color(p.texto));
        ui.add_space(8.0);
        egui::Grid::new("ajustes")
            .num_columns(3)
            .min_col_width(COL_AJUSTES)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                ui.label("Tema");
                let antes = self.tema;
                egui::ComboBox::from_id_salt("tema_aj")
                    .selected_text(self.tema.texto())
                    .show_ui(ui, |ui| {
                        for t in Tema::TODOS {
                            ui.selectable_value(&mut self.tema, t, t.texto());
                        }
                    });
                ui.label("");
                ui.end_row();
                if self.tema != antes {
                    self.tema.aplicar(ctx);
                    self.gravar_tema(ctx, self.tema);
                }
                ui.label("Localização");
                ui.label(match &self.ger.cep_salvo {
                    Some(c) => format!("CEP {c}"),
                    None => "não informada".into(),
                });
                if ui.link("trocar na aba Lojas").clicked() {
                    self.aba = Aba::Lojas;
                }
                ui.end_row();
                ui.label("Intervalo geral");
                campo_tempo(ui, "iv_geral", &mut self.ger.intervalo);
                ui.label(
                    RichText::new("de 5 min a 30 dias; cada produto pode ter o seu").color(p.fraco),
                );
                ui.end_row();
                ui.label("Tempo mínimo entre avisos");
                campo_tempo(ui, "iv_avisos", &mut self.ger.aviso);
                ui.label(
                    RichText::new("os avisos do Windows se juntam dentro deste tempo")
                        .color(p.fraco),
                );
                ui.end_row();
                self.linha_repetir(ui, ctx, p);
                self.linhas_janela(ui, ctx, p);
                self.linha_inicio(ui, p);
                ui.label("Pausa dos avisos");
                self.linha_pausa(ui);
                ui.label("");
                ui.end_row();
                ui.label("Alerta sonoro");
                self.linha_som(ui, ctx);
                ui.label(RichText::new("toca junto com os avisos do Windows").color(p.fraco));
                ui.end_row();
                self.linha_log(ui, ctx, p);
            });
        ui.add_space(6.0);
        ui.label(
            RichText::new(match self.proxima {
                Some(t) => format!(
                    "Próxima checagem automática: {}",
                    super::super::texto_dica(Some(t), 0)
                        .lines()
                        .nth(1)
                        .unwrap_or("")
                        .trim_start_matches("próxima checagem ")
                ),
                None => "A checagem automática começa quando houver produtos ativos.".into(),
            })
            .color(p.fraco),
        );
        if let Some(e) = &self.ger.erro_ajustes {
            ui.label(RichText::new(e).color(VERMELHO));
        }
        self.salvar_tempos(ctx);
    }

    /// Repetir os avisos nao confirmados: ligar, depois de quanto tempo e quantas vezes.
    fn linha_repetir(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: &Paleta) {
        ui.label("Repetir não confirmados");
        ui.horizontal(|ui| {
            if ui.checkbox(&mut self.ger.repetir, "após").changed() {
                let v = if self.ger.repetir { "1" } else { "0" };
                self.executar(ctx, move |b| {
                    gravar_ajuste(b, META_REPETIR, v).map(|_| "ajustes salvos".to_string())
                });
            }
            ui.add_enabled_ui(self.ger.repetir, |ui| {
                campo_tempo(ui, "iv_repetir", &mut self.ger.repetir_apos);
            });
            ui.add_enabled(
                self.ger.repetir,
                egui::DragValue::new(&mut self.ger.repetir_vezes)
                    .range(1..=REPETIR_MAX)
                    .speed(0.05)
                    .prefix("até ")
                    .custom_formatter(|n, _| {
                        format!("{n:.0} {}", if n == 1.0 { "vez" } else { "vezes" })
                    })
                    .custom_parser(|t| t.split_whitespace().find_map(|x| x.parse().ok())),
            );
        });
        ui.label(
            RichText::new("para confirmar, clique na notificação ou em \"Entendi\"").color(p.fraco),
        );
        ui.end_row();
    }

    /// Avisos do Windows e o que fazer ao fechar a janela.
    fn linhas_janela(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: &Paleta) {
        ui.label("Avisos do Windows");
        if ui
            .checkbox(&mut self.ger.avisos_ligados, "ligados")
            .changed()
        {
            let v = if self.ger.avisos_ligados { "1" } else { "0" };
            self.executar(ctx, move |b| {
                gravar_ajuste(b, META_AVISOS_LIGADOS, v).map(|_| "ajustes salvos".to_string())
            });
        }
        ui.label("");
        ui.end_row();
        ui.label("Ao fechar a janela");
        if ui
            .checkbox(&mut self.ger.fechar_bandeja, "continuar na bandeja")
            .changed()
        {
            let v = if self.ger.fechar_bandeja { "1" } else { "0" };
            self.executar(ctx, move |b| {
                gravar_ajuste(b, META_FECHAR, v).map(|_| "ajustes salvos".to_string())
            });
        }
        ui.label(
            RichText::new("para sair de vez, use \"Sair\" no menu do ícone da bandeja")
                .color(p.fraco),
        );
        ui.end_row();
    }

    /// Iniciar com o Windows (chave no registro).
    fn linha_inicio(&mut self, ui: &mut egui::Ui, p: &Paleta) {
        ui.label("Iniciar com o Windows");
        // relido com a aba aberta: pode ter mudado fora do app
        let mut quer = self.disco.dados.as_ref().is_some_and(|d| d.inicia_windows);
        if ui
            .add_enabled(
                cfg!(windows) && self.disco.dados.is_some(),
                egui::Checkbox::new(&mut quer, "abrir na bandeja ao ligar o PC"),
            )
            .changed()
        {
            let r = crate::sistema::definir_inicio(quer);
            let agora = crate::sistema::inicia_com_windows();
            if let Some(d) = &mut self.disco.dados {
                d.inicia_windows = agora;
            }
            crate::registro::ajuste("iniciar_com_windows", if agora { "1" } else { "0" });
            self.ger.msg = Some(match (r, agora == quer) {
                (Err(e), _) => Err(format!("Iniciar com o Windows: {e}")),
                (Ok(()), false) => {
                    Err("Iniciar com o Windows: o registro não aceitou a mudança".to_string())
                }
                (Ok(()), true) => Ok(if agora {
                    "vai iniciar com o Windows".to_string()
                } else {
                    "não vai mais iniciar com o Windows".to_string()
                }),
            });
            self.ger.msg_em = None;
        }
        ui.label(
            RichText::new("conferido no registro do Windows com esta aba aberta").color(p.fraco),
        );
        ui.end_row();
    }

    /// Log em disco: ligar, desligar e abrir.
    fn linha_log(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: &Paleta) {
        ui.label("Log em disco");
        let mut log = crate::registro::ligado();
        if ui
            .checkbox(&mut log, "gravar checagens, ajustes e erros")
            .changed()
        {
            let pasta = self.banco.parent().map(Path::to_path_buf);
            if log {
                crate::registro::configurar(pasta);
                crate::registro::gravar("app", "log ligado");
            } else {
                crate::registro::gravar("app", "log desligado");
                crate::registro::configurar(None);
            }
            self.disco.reler();
            let v = if log { "1" } else { "0" };
            self.executar(ctx, move |b| {
                b.gravar_meta(crate::registro::META_LOG, v)
                    .map(|_| "ajustes salvos".to_string())
            });
        }
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "{} na pasta dos dados, até 5 MB (gira sozinho)",
                    crate::registro::ARQUIVO
                ))
                .color(p.fraco),
            );
            if let Some(d) = self.banco.parent() {
                let arq = d.join(crate::registro::ARQUIVO);
                if self
                    .disco
                    .dados
                    .as_ref()
                    .is_some_and(|d| d.tam_log.is_some())
                    && ui.link("abrir").clicked()
                {
                    crate::sistema::abrir_pasta(&arq);
                }
            }
        });
        ui.end_row();
    }

    /// Salva os tempos sozinho: 0,7 s depois da ultima mudanca, com o mouse solto.
    fn salvar_tempos(&mut self, ctx: &egui::Context) {
        let atual = (
            self.ger.intervalo.minutos(),
            self.ger.aviso.minutos(),
            self.ger.repetir_apos.minutos(),
            self.ger.repetir_vezes,
        );
        let agora = ctx.input(|i| i.time);
        if self.ger.carregado && atual != self.ger.visto {
            self.ger.visto = atual;
            self.ger.mudou_em = agora;
        }
        if self.ger.carregado && atual != self.ger.salvo {
            let solto = !ctx.input(|i| i.pointer.any_down());
            if solto && agora - self.ger.mudou_em > 0.7 && !self.ger.gravando {
                let (iv, av, rep, vezes) = atual;
                let ok = validar_intervalo(iv).and_then(|iv| {
                    if !(0..=1440).contains(&av) {
                        Err("o tempo entre avisos vai de 0 a 1 dia".to_string())
                    } else if !REPETIR_FAIXA.contains(&rep) {
                        Err("a repetição dos avisos vai de 5 minutos a 1 dia".to_string())
                    } else {
                        Ok((iv, av))
                    }
                });
                self.ger.salvo = atual;
                match ok {
                    Ok((iv, av)) => {
                        self.ger.erro_ajustes = None;
                        self.executar(ctx, move |b| {
                            gravar_ajuste(b, META_INTERVALO, &iv.to_string())?;
                            gravar_ajuste(b, META_AVISO, &av.to_string())?;
                            gravar_ajuste(b, META_REPETIR_MIN, &rep.to_string())?;
                            gravar_ajuste(b, META_REPETIR_VEZES, &vezes.to_string())?;
                            Ok("ajustes salvos".into())
                        });
                    }
                    Err(e) => self.ger.erro_ajustes = Some(e),
                }
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(300));
            }
        }
    }

    /// Baixa e aplica a versao nova numa thread (o app reinicia ao terminar).
    pub(in crate::tela) fn iniciar_atualizacao(
        &mut self,
        ctx: &egui::Context,
        n: crate::atualizacao::Novidade,
    ) {
        if self.ger.atualizando {
            return;
        }
        self.ger.atualizando = true;
        self.ger.erro_atualizacao = None;
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = crate::atualizacao::aplicar(&n);
            let _ = tx.send(Msg::Ger(MsgG::Aplicada(r)));
            ctx.request_repaint();
        });
    }

    /// Janela "Atualizar para a versao x?" (aberta pelo aviso de versao nova).
    pub(in crate::tela) fn janela_atualizar(&mut self, ctx: &egui::Context, p: &Paleta) {
        if !self.ger.perguntar_atualizacao {
            return;
        }
        let Some(n) = self.ger.novidade.clone() else {
            self.ger.perguntar_atualizacao = false;
            return;
        };
        let (mut atualizar, mut fechar) = (false, false);
        let r = egui::Modal::new(egui::Id::unique("perguntar_atualizacao")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.label(
                RichText::new(format!("Atualizar para a versão {}?", n.versao)).font(negrito(18.0)),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!(
                    "Você está na {}. O app baixa a versão nova, confere o SHA-256 e reinicia.",
                    env!("CARGO_PKG_VERSION")
                ))
                .color(p.fraco),
            );
            if let Some(e) = &self.ger.erro_atualizacao {
                ui.add_space(4.0);
                ui.label(RichText::new(format!("A atualização falhou: {e}")).color(VERMELHO));
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if self.ger.atualizando {
                    ui.spinner();
                    ui.label(RichText::new("baixando…").color(p.fraco));
                } else {
                    atualizar = ui
                        .add(
                            egui::Button::new(
                                RichText::new("Atualizar agora").color(Color32::WHITE),
                            )
                            .fill(AZUL),
                        )
                        .clicked();
                    if !n.pagina.is_empty()
                        && ui
                            .button("Ver novidades")
                            .on_hover_text(&n.pagina)
                            .clicked()
                    {
                        crate::sistema::abrir_url(&n.pagina);
                    }
                    fechar = ui.button("Agora não").clicked();
                }
            });
        });
        if atualizar {
            self.iniciar_atualizacao(ctx, n);
        } else if fechar || (r.should_close() && !self.ger.atualizando) {
            self.ger.perguntar_atualizacao = false;
        }
    }

    pub(in crate::tela) fn sobre(&mut self, ui: &mut egui::Ui, p: &Paleta) {
        let pasta = self
            .banco
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        egui::Grid::new("sobre")
            .num_columns(2)
            .min_col_width(COL_AJUSTES)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                ui.label("Versão");
                ui.label(format!(
                    "{}{}",
                    env!("CARGO_PKG_VERSION"),
                    match &self.disco.dados {
                        Some(d) if d.instalado => " (instalado)",
                        Some(_) => " (portátil)",
                        None => "",
                    }
                ));
                ui.end_row();
                ui.label("Atualizações");
                ui.horizontal(|ui| {
                    if ui
                        .checkbox(
                            &mut self.ger.procurar_auto,
                            "procurar sozinho (1 vez por dia)",
                        )
                        .changed()
                    {
                        let v = if self.ger.procurar_auto { "1" } else { "0" };
                        self.executar(ui.ctx(), move |b| {
                            gravar_ajuste(b, META_PROCURAR, v).map(|_| "ajustes salvos".to_string())
                        });
                    }
                    let pode = !self.ger.procurando && !self.ger.atualizando;
                    if ui
                        .add_enabled(pode, egui::Button::new("Procurar agora"))
                        .clicked()
                    {
                        self.ger.procurando = true;
                        let (tx, ctx) = (self.tx.clone(), ui.ctx().clone());
                        std::thread::spawn(move || {
                            let r = crate::atualizacao::procurar();
                            let _ = tx.send(Msg::Ger(MsgG::Atualizacao(r, true)));
                            ctx.request_repaint();
                        });
                    }
                    if self.ger.procurando {
                        ui.spinner();
                    }
                });
                ui.end_row();
                if let Some(n) = self.ger.novidade.clone() {
                    ui.label("");
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("Versão {} disponível", n.versao))
                                .strong()
                                .color(VERDE),
                        );
                        if !n.pagina.is_empty()
                            && ui.link("ver novidades").on_hover_text(&n.pagina).clicked()
                        {
                            crate::sistema::abrir_url(&n.pagina);
                        }
                        let pode = !self.ger.atualizando;
                        if ui
                            .add_enabled(
                                pode,
                                egui::Button::new(
                                    RichText::new("Atualizar agora").color(Color32::WHITE),
                                )
                                .fill(AZUL),
                            )
                            .clicked()
                        {
                            self.iniciar_atualizacao(ui.ctx(), n.clone());
                        }
                        if self.ger.atualizando {
                            ui.spinner();
                            ui.label(RichText::new("baixando…").color(p.fraco));
                        }
                    });
                    ui.end_row();
                }
                ui.label("Pasta dos dados");
                ui.horizontal(|ui| {
                    ui.label(RichText::new(pasta.display().to_string()).color(p.fraco));
                    if ui.button("Abrir").clicked() {
                        crate::sistema::abrir_pasta(&pasta);
                    }
                });
                ui.end_row();
            });
    }
}
