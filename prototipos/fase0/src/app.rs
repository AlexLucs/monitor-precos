//! A janela da fase 0: Grafico, Testes, Ajustes e Registro.

use std::path::PathBuf;
use std::time::Duration;

use eframe::egui;
use egui_plot::{HLine, Line, LineStyle, Plot, PlotPoint, Points};

use crate::ajustes::{Ajustes, INTERVALO_MAX_S, INTERVALO_MIN_S};
use crate::grafico::{self, Ponto};
use crate::motor;
use crate::plataforma;
use crate::sinal::{self, Pedido, Tela};

const QTD_PONTOS: usize = 1000;
const ALVO_CENTAVOS: i64 = 750;

pub struct App {
    tela: Tela,
    ajustes: Ajustes,
    caminho_ajustes: PathBuf,
    pontos: Vec<Ponto>,
    /// Pontos do grafico em degraus, prontos para emprestar ao egui_plot a cada quadro.
    degraus: Vec<PlotPoint>,
    /// Estado da janela segundo nos (o egui nao desenha quando escondida).
    visivel: bool,
    /// true quando o pedido de fechar e para sair de verdade.
    saindo: bool,
    quadros: u64,
    /// So mede a abertura quando a janela comecou visivel.
    medir_abertura: bool,
    primeiro_quadro: Option<Duration>,
    _bandeja: Option<plataforma::Bandeja>,
    situacao_bandeja: String,
    mensagem: String,
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        ajustes: Ajustes,
        caminho_ajustes: PathBuf,
        comecar_escondida: bool,
    ) -> Self {
        sinal::guardar_contexto(&cc.egui_ctx);
        guardar_hwnd(cc);

        // A bandeja precisa ser criada com o laco de eventos ja rodando (aqui).
        let (bandeja, situacao_bandeja) = match plataforma::criar_bandeja() {
            Ok(b) => (Some(b), "Ícone na bandeja criado.".to_string()),
            Err(e) => (None, format!("Bandeja indisponível: {e}")),
        };
        motor::registrar(&situacao_bandeja);

        // Dados do grafico: 1000 checagens, a cada 8 h, terminando agora.
        let agora = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let inicio = agora - (QTD_PONTOS as i64 - 1) * 8 * 3600;
        let pontos = grafico::gerar_historico(QTD_PONTOS, inicio, 2026);
        let degraus = grafico::degraus(&pontos)
            .into_iter()
            .map(|[x, y]| PlotPoint::new(x, y))
            .collect();

        Self {
            tela: Tela::Testes,
            ajustes,
            caminho_ajustes,
            pontos,
            degraus,
            visivel: !comecar_escondida,
            saindo: false,
            quadros: 0,
            medir_abertura: !comecar_escondida,
            primeiro_quadro: None,
            _bandeja: bandeja,
            situacao_bandeja,
            mensagem: String::new(),
        }
    }

    fn salvar_ajustes(&mut self) {
        if let Err(e) = self.ajustes.salvar(&self.caminho_ajustes) {
            self.mensagem = format!("Não consegui salvar os ajustes: {e}");
        }
        motor::com_estado(|e| {
            e.ligado = self.ajustes.motor_ligado;
            e.intervalo_s = self.ajustes.intervalo_motor_s;
            e.avisar = self.ajustes.avisar_no_motor;
            e.id_proprio = self.ajustes.id_proprio;
        });
    }

    fn esconder(&mut self, ctx: &egui::Context, motivo: &str) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        self.visivel = false;
        motor::registrar(&format!("Janela escondida na bandeja ({motivo})"));
    }

    fn mostrar(&mut self, ctx: &egui::Context, tela: Option<Tela>) {
        if let Some(t) = tela {
            self.tela = t;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        if !self.visivel {
            motor::registrar("Janela reaberta");
        }
        self.visivel = true;
    }

    fn aviso_teste(&mut self) {
        let r = plataforma::enviar_aviso(
            "Aviso de teste",
            "Clique aqui para abrir a janela no gráfico.",
            self.ajustes.id_proprio,
        );
        match r {
            Ok(()) => {
                motor::com_estado(|e| e.avisos_enviados += 1);
                motor::registrar("Aviso de teste enviado");
            }
            Err(e) => motor::registrar(&format!("Falha ao enviar aviso: {e}")),
        }
    }

    fn tela_grafico(&mut self, ui: &mut egui::Ui) {
        ui.heading("Gráfico");
        let Some((menor, maior)) = grafico::extremos(&self.pontos) else {
            return;
        };
        ui.label(format!(
            "{} checagens sintéticas, a cada 8 h. Menor {} em {}, maior {} em {}. \
             Role para zoom, arraste para mover, duplo clique para voltar.",
            self.pontos.len(),
            grafico::reais(menor.centavos),
            grafico::data_hora(menor.segundos),
            grafico::reais(maior.centavos),
            grafico::data_hora(maior.segundos),
        ));
        let alvo = ALVO_CENTAVOS as f64 / 100.0;
        Plot::new("historico")
            .x_axis_formatter(|m, _| grafico::rotulo_eixo(m.value))
            .y_axis_formatter(|m, _| format!("{:.2}", m.value).replace('.', ","))
            .label_formatter(|pos| {
                let p = match pos {
                    egui_plot::HoverPosition::NearDataPoint { position, .. }
                    | egui_plot::HoverPosition::Elsewhere { position } => position,
                };
                let seg = (p.x * 86_400.0) as i64;
                let cent = (p.y * 100.0).round() as i64;
                Some(format!(
                    "{}\n{}",
                    grafico::data_hora(seg),
                    grafico::reais(cent)
                ))
            })
            .show(ui, |plot| {
                plot.line(Line::new("Preço", self.degraus.as_slice()).width(1.5));
                plot.hline(
                    HLine::new("Alvo", alvo)
                        .style(LineStyle::dashed_loose())
                        .color(egui::Color32::from_rgb(0xd9, 0x48, 0x2b)),
                );
                plot.points(
                    Points::new(
                        "Menor e maior",
                        vec![
                            [grafico::dias(menor.segundos), menor.centavos as f64 / 100.0],
                            [grafico::dias(maior.segundos), maior.centavos as f64 / 100.0],
                        ],
                    )
                    .radius(4.0),
                );
            });
    }

    fn tela_testes(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.heading("Testes da fase 0");
        ui.label("Cada item abaixo é um ponto que precisa funcionar no Windows.");
        ui.add_space(8.0);

        ui.label(egui::RichText::new("1. Bandeja").strong());
        ui.label(&self.situacao_bandeja);
        if ui.button("Esconder na bandeja agora").clicked() {
            self.esconder(ctx, "botão");
        }
        ui.label("Depois, clique no ícone da bandeja para reabrir. O botão direito abre o menu.");
        ui.add_space(8.0);

        ui.label(egui::RichText::new("2. Aviso clicável").strong());
        if ui.button("Enviar aviso de teste").clicked() {
            self.aviso_teste();
        }
        ui.label(
            "Clique no aviso: a janela deve abrir na tela Gráfico. \
             Teste também com a janela escondida.",
        );
        ui.add_space(8.0);

        ui.label(egui::RichText::new("3. Motor com a janela escondida").strong());
        let e = motor::ler();
        ui.label(format!(
            "Checagens simuladas: {} · avisos enviados: {} · preço atual {}",
            e.checagens,
            e.avisos_enviados,
            grafico::reais(e.preco_centavos)
        ));
        ui.label(format!(
            "CPU do processo: {:.2}% · memória: {:.1} MB · ciclos com a janela escondida: {}",
            e.cpu_pct,
            e.memoria as f64 / 1_048_576.0,
            e.quadros_escondida
        ));
        ui.label(
            "Esconda a janela por alguns minutos: as checagens devem continuar, \
             e a CPU deve ficar perto de 0%.",
        );
        ui.add_space(8.0);

        ui.label(egui::RichText::new("4. Abertura").strong());
        match self.primeiro_quadro {
            Some(d) => ui.label(format!(
                "Primeiro quadro em {} ms (meta: < 1000 ms)",
                d.as_millis()
            )),
            None => ui.label("Primeiro quadro: aberto escondido, sem medida."),
        };
        ui.add_space(8.0);

        ui.label(egui::RichText::new("5. Instância única").strong());
        ui.label("Abra o .exe de novo: em vez de outra cópia, esta janela deve aparecer.");
    }

    fn tela_ajustes(&mut self, ui: &mut egui::Ui) {
        ui.heading("Ajustes");
        let mut mudou = false;

        let antes = self.ajustes.iniciar_com_windows;
        ui.checkbox(
            &mut self.ajustes.iniciar_com_windows,
            "Iniciar com o Windows (na bandeja)",
        );
        if antes != self.ajustes.iniciar_com_windows {
            mudou = true;
            match plataforma::definir_inicio_windows(self.ajustes.iniciar_com_windows) {
                Ok(()) => motor::registrar(if self.ajustes.iniciar_com_windows {
                    "Início com o Windows ligado"
                } else {
                    "Início com o Windows desligado"
                }),
                Err(e) => self.mensagem = format!("Início com o Windows: {e}"),
            }
        }
        match plataforma::inicio_windows_atual() {
            Some(v) => ui.small(format!("No registro: {v}")),
            None => ui.small("No registro: nada"),
        };

        mudou |= ui
            .checkbox(
                &mut self.ajustes.fechar_para_bandeja,
                "Fechar (X) esconde na bandeja",
            )
            .changed();
        mudou |= ui
            .checkbox(
                &mut self.ajustes.minimizar_para_bandeja,
                "Minimizar esconde na bandeja",
            )
            .changed();
        ui.separator();
        mudou |= ui
            .checkbox(&mut self.ajustes.motor_ligado, "Motor simulado ligado")
            .changed();
        mudou |= ui
            .add(
                egui::Slider::new(
                    &mut self.ajustes.intervalo_motor_s,
                    INTERVALO_MIN_S..=INTERVALO_MAX_S,
                )
                .logarithmic(true)
                .text("segundos entre checagens"),
            )
            .changed();
        mudou |= ui
            .checkbox(
                &mut self.ajustes.avisar_no_motor,
                "Avisar quando o preço simulado mudar",
            )
            .changed();
        ui.separator();
        ui.label("Identificador usado nos avisos:");
        mudou |= ui
            .radio_value(
                &mut self.ajustes.id_proprio,
                true,
                format!(
                    "Próprio ({}), registrado sem administrador",
                    plataforma::ID_APP
                ),
            )
            .changed();
        mudou |= ui
            .radio_value(
                &mut self.ajustes.id_proprio,
                false,
                "PowerShell (só para comparar)",
            )
            .changed();
        ui.small(if plataforma::id_app_registrado() {
            "Identificador próprio: registrado."
        } else {
            "Identificador próprio: não registrado."
        });
        if ui.button("Registrar identificador de novo").clicked() {
            match plataforma::registrar_id_app() {
                Ok(()) => motor::registrar("Identificador registrado"),
                Err(e) => self.mensagem = format!("Identificador: {e}"),
            }
        }
        ui.separator();
        if ui
            .button("Remover tudo que o teste gravou no registro")
            .on_hover_text("Apaga a entrada de início com o Windows e o identificador dos avisos.")
            .clicked()
        {
            match plataforma::remover_registros() {
                Ok(()) => {
                    self.ajustes.iniciar_com_windows = false;
                    mudou = true;
                    motor::registrar("Registros removidos");
                }
                Err(e) => self.mensagem = format!("Remover registros: {e}"),
            }
        }
        if mudou {
            self.salvar_ajustes();
        }
    }

    fn tela_registro(&mut self, ui: &mut egui::Ui) {
        ui.heading("Registro");
        let e = motor::ler();
        egui::ScrollArea::vertical()
            .stick_to_bottom(true)
            .auto_shrink(false)
            .show(ui, |ui| {
                for l in &e.registro {
                    ui.monospace(l);
                }
            });
    }
}

fn guardar_hwnd(cc: &eframe::CreationContext<'_>) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    if let Ok(h) = cc.window_handle()
        && let RawWindowHandle::Win32(w) = h.as_raw()
    {
        plataforma::guardar_janela(w.hwnd.get());
    }
}

impl eframe::App for App {
    /// Roda antes de cada desenho e tambem com a janela escondida (quando acordada).
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.visivel {
            motor::com_estado(|e| e.quadros_escondida += 1);
        }

        for p in sinal::retirar() {
            match p {
                Pedido::Mostrar(t) => self.mostrar(ctx, t),
                Pedido::AvisoTeste => self.aviso_teste(),
                Pedido::Sair => {
                    motor::registrar("Saindo pelo menu da bandeja");
                    self.saindo = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }

        let (fechar, minimizada) = ctx.input(|i| {
            (
                i.viewport().close_requested(),
                i.viewport().minimized.unwrap_or(false),
            )
        });
        if fechar && !self.saindo && self.ajustes.fechar_para_bandeja && self._bandeja.is_some() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.esconder(ctx, "fechar");
        }
        if minimizada
            && self.visivel
            && self.ajustes.minimizar_para_bandeja
            && self._bandeja.is_some()
        {
            self.esconder(ctx, "minimizar");
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.quadros += 1;
        if self.medir_abertura && self.primeiro_quadro.is_none() {
            self.primeiro_quadro = Some(motor::inicio().elapsed());
            motor::registrar(&format!(
                "Primeiro quadro desenhado em {} ms",
                motor::inicio().elapsed().as_millis()
            ));
        }
        let ctx = ui.ctx().clone();

        egui::Panel::left("menu")
            .resizable(false)
            .default_size(130.0)
            .show(ui, |ui| {
                ui.add_space(6.0);
                ui.selectable_value(&mut self.tela, Tela::Testes, "Testes");
                ui.selectable_value(&mut self.tela, Tela::Grafico, "Gráfico");
                ui.selectable_value(&mut self.tela, Tela::Ajustes, "Ajustes");
                ui.selectable_value(&mut self.tela, Tela::Registro, "Registro");
            });

        egui::CentralPanel::default().show(ui, |ui| {
            if !self.mensagem.is_empty() {
                ui.colored_label(egui::Color32::from_rgb(0xd9, 0x48, 0x2b), &self.mensagem);
                if ui.small_button("OK").clicked() {
                    self.mensagem.clear();
                }
                ui.separator();
            }
            match self.tela {
                Tela::Grafico => self.tela_grafico(ui),
                Tela::Testes => self.tela_testes(ui, &ctx),
                Tela::Ajustes => self.tela_ajustes(ui),
                Tela::Registro => self.tela_registro(ui),
            }
        });

        // Atualiza os numeros do motor de vez em quando enquanto visivel.
        ctx.request_repaint_after(Duration::from_secs(1));
    }
}
