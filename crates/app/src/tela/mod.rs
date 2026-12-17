//! A janela do app (fase 3): vitrine, historico e comparar, sobre o banco da fase 2.
//! Leituras do banco, fotos e checagem rodam em threads; a tela so recebe mensagens.

pub mod formulario;
pub mod gerenciar;
pub mod historico;
pub mod modelo;
pub mod tema;
pub mod vitrine;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use dados::{Banco, Cartao, PontoSerie};
use eframe::egui::{self, Color32, CornerRadius, RichText};

use crate::agenda::{Agenda, Evento, Pedido};
use crate::sistema::{self, ItemBandeja};
use modelo::{Ordem, filtrar, ordenar, unidade};
use tema::{AZUL, AZUL_ESCURO, Tema, negrito};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Aba {
    Produtos,
    Historico,
    Comparar,
    Cadastro,
    Avisos,
    Lojas,
    Ajustes,
}

struct Info {
    lojas: usize,
    tem_local: bool,
}

enum Msg {
    Vitrine(Result<(Vec<Cartao>, Info), String>),
    Series(u64, Result<HashMap<String, Vec<PontoSerie>>, String>),
    Foto(String, String),
    Ger(gerenciar::MsgG),
    Agenda(crate::agenda::Evento),
    AbrirAvisos,
}

pub struct App {
    banco: PathBuf,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    aba: Aba,
    tema: Tema,
    busca: String,
    ordem: Ordem,
    cartoes: Vec<Cartao>,
    info: Option<Info>,
    carregando: bool,
    erro: Option<String>,
    checando: bool,
    status: String,
    fotos: HashMap<String, String>,
    fotos_pedidas: HashSet<String>,
    selecionado: Option<String>,
    periodo: i64,
    por_unidade: bool,
    series: HashMap<String, Vec<PontoSerie>>,
    pedido_series: u64,
    chave_series: (Vec<String>, i64),
    comparar: Vec<String>,
    ger: gerenciar::Gerenciar,
    agenda: crate::agenda::Agenda,
    janela: sistema::Janela,
    bandeja: Option<sistema::Bandeja>,
    proxima: Option<i64>,
}

/// Inicio do periodo da vitrine (minigraficos de 30 dias).
const DIAS_VITRINE: i64 = 30;

impl App {
    pub fn novo(
        cc: &eframe::CreationContext<'_>,
        banco: PathBuf,
        unica: std::net::TcpListener,
    ) -> App {
        tema::instalar(&cc.egui_ctx);
        egui_extras::install_image_loaders(&cc.egui_ctx);
        Tema::Claro.aplicar(&cc.egui_ctx);
        let (tx, rx) = channel();
        let janela = sistema::janela(cc);
        let ctx = cc.egui_ctx.clone();
        sistema::ouvir_instancias(unica, move || {
            sistema::mostrar(janela);
            ctx.request_repaint();
        });
        let (tx_a, ctx_a) = (tx.clone(), cc.egui_ctx.clone());
        let (tx_n, ctx_n) = (tx.clone(), cc.egui_ctx.clone());
        let agenda = Agenda::iniciar(
            banco.clone(),
            move |e| {
                let _ = tx_a.send(Msg::Agenda(e));
                ctx_a.request_repaint();
            },
            move |t, c| {
                let (tx, ctx) = (tx_n.clone(), ctx_n.clone());
                sistema::notificar(t, c, move || {
                    let _ = tx.send(Msg::AbrirAvisos);
                    sistema::mostrar(janela);
                    ctx.request_repaint();
                });
            },
        );
        let pedidos = std::sync::Mutex::new(agenda.tx.clone());
        let ctx_b = cc.egui_ctx.clone();
        let bandeja = sistema::Bandeja::criar(move |item| {
            let enviar = |p: Pedido| {
                if let Ok(t) = pedidos.lock() {
                    let _ = t.send(p);
                }
            };
            match item {
                ItemBandeja::Abrir => sistema::mostrar(janela),
                ItemBandeja::Checar => enviar(Pedido::ChecarTudo),
                ItemBandeja::Pausar => enviar(Pedido::PausarAvisos(
                    chrono::Local::now().timestamp() + 3600,
                )),
                ItemBandeja::Sair => std::process::exit(0),
            }
            ctx_b.request_repaint();
        })
        .ok();
        let mut app = App {
            banco,
            tx,
            rx,
            aba: Aba::Produtos,
            tema: Tema::Claro,
            busca: String::new(),
            ordem: Ordem::Desconto,
            cartoes: Vec::new(),
            info: None,
            carregando: false,
            erro: None,
            checando: false,
            status: String::new(),
            fotos: HashMap::new(),
            fotos_pedidas: HashSet::new(),
            selecionado: None,
            periodo: 30,
            por_unidade: false,
            series: HashMap::new(),
            pedido_series: 0,
            chave_series: (Vec::new(), 0),
            comparar: Vec::new(),
            ger: gerenciar::Gerenciar::default(),
            agenda,
            janela,
            bandeja,
            proxima: None,
        };
        app.carregar(&cc.egui_ctx);
        app.carregar_ger(&cc.egui_ctx);
        app
    }

    fn carregar(&mut self, ctx: &egui::Context) {
        self.carregando = true;
        let (tx, banco, ctx) = (self.tx.clone(), self.banco.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = ler_vitrine(&banco);
            let _ = tx.send(Msg::Vitrine(r));
            ctx.request_repaint();
        });
    }

    fn pedir_series(&mut self, ctx: &egui::Context, bcs: Vec<String>) {
        let chave = (bcs.clone(), self.periodo);
        if self.chave_series == chave {
            return;
        }
        self.chave_series = chave;
        self.pedido_series += 1;
        let (id, tx, banco, ctx) = (
            self.pedido_series,
            self.tx.clone(),
            self.banco.clone(),
            ctx.clone(),
        );
        let desde = modelo::desde_dias(self.periodo);
        std::thread::spawn(move || {
            let r = (|| {
                let b = Banco::abrir(&banco)?;
                let mut m = HashMap::new();
                for bc in bcs {
                    let s = b.serie(&bc, &desde)?;
                    m.insert(bc, s);
                }
                Ok(m)
            })();
            let _ = tx.send(Msg::Series(id, r));
            ctx.request_repaint();
        });
    }

    fn checar_agora(&mut self, _ctx: &egui::Context) {
        self.checando = true;
        self.status = "checando os preços…".into();
        let _ = self.agenda.tx.send(Pedido::ChecarTudo);
    }

    /// Avisa a agenda que produtos, lojas ou ajustes mudaram.
    fn acordar_agenda(&self) {
        let _ = self.agenda.tx.send(Pedido::Acordar);
    }

    /// Baixa (ou le do cache) as fotos que faltam, uma por vez, numa thread.
    fn pedir_fotos(&mut self, ctx: &egui::Context) {
        let faltam: Vec<(String, String)> = self
            .cartoes
            .iter()
            .filter(|c| !self.fotos_pedidas.contains(&c.barcode))
            .filter_map(|c| c.foto.clone().map(|f| (c.barcode.clone(), f)))
            .collect();
        if faltam.is_empty() {
            return;
        }
        self.fotos_pedidas
            .extend(faltam.iter().map(|(b, _)| b.clone()));
        let pasta = pasta_fotos(&self.banco);
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let cliente = mateus::http::Cliente::novo("");
            for (bc, url) in faltam {
                let ext = extensao(&url);
                let arquivo = pasta.join(format!("{bc}.{ext}"));
                let bytes = match std::fs::read(&arquivo) {
                    Ok(b) => b,
                    Err(_) => {
                        match cliente.baixar(&url, 3 * 1024 * 1024, Duration::from_secs(15)) {
                            Ok(b) => {
                                let _ = std::fs::create_dir_all(&pasta);
                                let _ = std::fs::write(&arquivo, &b);
                                b
                            }
                            Err(_) => continue,
                        }
                    }
                };
                let uri = format!("bytes://foto/{bc}.{ext}");
                ctx.include_bytes(uri.clone(), bytes);
                let _ = tx.send(Msg::Foto(bc, uri));
                ctx.request_repaint();
            }
        });
    }

    fn receber(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Vitrine(Ok((c, info))) => {
                    self.cartoes = c;
                    self.info = Some(info);
                    self.carregando = false;
                    self.erro = None;
                    self.chave_series = (Vec::new(), 0);
                    self.pedir_fotos(ctx);
                }
                Msg::Vitrine(Err(e)) => {
                    self.carregando = false;
                    self.erro = Some(e);
                }
                Msg::Series(id, r) if id == self.pedido_series => match r {
                    Ok(s) => self.series = s,
                    Err(e) => self.erro = Some(e),
                },
                Msg::Series(..) => {}
                Msg::Agenda(Evento::Checando(b)) => {
                    self.checando = b;
                    if b {
                        self.status = "checando os preços…".into();
                    }
                }
                Msg::Agenda(Evento::Checagem(r)) => {
                    match r {
                        Ok(t) => self.status = t,
                        Err(e) => self.status = format!("erro na checagem: {e}"),
                    }
                    self.carregar(ctx);
                    self.carregar_ger(ctx);
                }
                Msg::Agenda(Evento::Situacao { proxima, nao_lidos }) => {
                    self.proxima = proxima;
                    self.ger.nao_lidos = nao_lidos;
                    if let Some(b) = &self.bandeja {
                        b.dica(&texto_dica(proxima, nao_lidos));
                    }
                }
                Msg::AbrirAvisos => self.aba = Aba::Avisos,
                Msg::Foto(bc, uri) => {
                    self.fotos.insert(bc, uri);
                }
                Msg::Ger(m) => self.receber_ger(ctx, m),
            }
        }
    }

    fn topo(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::Panel::top("topo")
            .exact_size(64.0)
            .frame(
                egui::Frame::new()
                    .fill(AZUL)
                    .inner_margin(egui::Margin::symmetric(20, 0)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(
                        RichText::new("Monitor de Preços")
                            .font(negrito(20.0))
                            .color(Color32::WHITE),
                    );
                    ui.add_space(12.0);
                    if let Some(i) = &self.info {
                        let local = if i.tem_local {
                            "localização salva"
                        } else {
                            "sem localização"
                        };
                        ui.label(
                            RichText::new(format!("{} lojas · {local}", i.lojas))
                                .color(Color32::WHITE)
                                .size(13.0),
                        );
                    }
                    if let Some(n) = &self.ger.novidade {
                        ui.add_space(8.0);
                        let b = egui::Button::new(
                            RichText::new(format!("Versão {} disponível", n.versao))
                                .color(Color32::WHITE)
                                .size(13.0),
                        )
                        .fill(tema::VERDE);
                        if ui.add(b).clicked() {
                            self.aba = Aba::Ajustes;
                        }
                    }
                    ui.add_space(12.0);
                    let botao = 150.0;
                    let largura = (ui.available_width() - botao - 24.0).max(120.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.busca)
                            .hint_text("Buscar nos produtos monitorados")
                            .desired_width(largura)
                            .margin(egui::Margin::symmetric(10, 8)),
                    );
                    let texto = if self.checando {
                        "Checando…"
                    } else {
                        "Checar agora"
                    };
                    let b = egui::Button::new(RichText::new(texto).font(negrito(14.0)).color(AZUL))
                        .fill(Color32::WHITE)
                        .corner_radius(CornerRadius::same(6))
                        .min_size(egui::vec2(botao, 38.0));
                    if ui.add_enabled(!self.checando, b).clicked() {
                        self.checar_agora(ctx);
                    }
                });
            });
        egui::Panel::top("abas")
            .exact_size(42.0)
            .frame(
                egui::Frame::new()
                    .fill(AZUL_ESCURO)
                    .inner_margin(egui::Margin::symmetric(20, 0)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let avisos = if self.ger.nao_lidos > 0 {
                        format!("Avisos ({})", self.ger.nao_lidos)
                    } else {
                        "Avisos".to_string()
                    };
                    for (aba, nome) in [
                        (Aba::Produtos, "Produtos"),
                        (Aba::Historico, "Histórico"),
                        (Aba::Comparar, "Comparar"),
                        (Aba::Cadastro, "Cadastro"),
                        (Aba::Avisos, avisos.as_str()),
                        (Aba::Lojas, "Lojas"),
                        (Aba::Ajustes, "Ajustes"),
                    ] {
                        let ativo = self.aba == aba;
                        let t = RichText::new(nome).size(14.0).color(Color32::WHITE);
                        let t = if ativo { t.font(negrito(14.0)) } else { t };
                        // desenho proprio: o botao do egui muda a margem ao passar o mouse
                        let galeria = egui::WidgetText::from(t).into_galley(
                            ui,
                            Some(egui::TextWrapMode::Extend),
                            f32::INFINITY,
                            egui::TextStyle::Button,
                        );
                        let tam = egui::vec2(galeria.size().x + 24.0, 42.0);
                        let (rect, resp) = ui.allocate_exact_size(tam, egui::Sense::click());
                        let fundo = if ativo {
                            Color32::from_black_alpha(40)
                        } else if resp.hovered() {
                            Color32::from_white_alpha(18)
                        } else {
                            Color32::TRANSPARENT
                        };
                        ui.painter().rect_filled(rect, 4.0, fundo);
                        let pos = rect.center() - galeria.size() / 2.0;
                        ui.painter().galley(pos, galeria, Color32::WHITE);
                        if resp
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            self.aba = aba;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        egui::ComboBox::from_id_salt("tema")
                            .selected_text(RichText::new(format!("Tema: {}", self.tema.texto())))
                            .show_ui(ui, |ui| {
                                for t in Tema::TODOS {
                                    if ui.selectable_value(&mut self.tema, t, t.texto()).clicked() {
                                        t.aplicar(ctx);
                                        self.gravar_tema(ctx, t);
                                    }
                                }
                            });
                    });
                });
            });
    }

    fn produtos(&mut self, ui: &mut egui::Ui, p: &tema::Paleta) {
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
                    .unwrap_or_else(|| "-".into());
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

    fn lista_lateral(&mut self, ui: &mut egui::Ui, multipla: bool) {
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

    fn controles(&mut self, ui: &mut egui::Ui, escala: bool) {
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

    fn historico(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: &tema::Paleta) {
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
            return;
        };
        self.pedir_series(ctx, vec![bc.clone()]);
        ui.label(RichText::new(&c.nome).font(negrito(20.0)).color(p.texto));
        self.controles(ui, true);
        let serie = self.series.get(&bc).cloned().unwrap_or_default();
        ui.horizontal(|ui| {
            if ui.button("Exportar CSV").clicked() {
                self.status = match exportar_csv(&self.banco, &c, &serie) {
                    Ok(cam) => format!("CSV gravado em {}", cam.display()),
                    Err(e) => format!("CSV: {e}"),
                };
            }
            ui.label(RichText::new(format!("{} checagens no período", serie.len())).color(p.fraco));
        });
        historico::grafico_produto(ui, &c, &serie, self.por_unidade, p);
        ui.add_space(8.0);
        historico::tabela(ui, &c, &serie, p);
    }

    fn comparar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: &tema::Paleta) {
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
        historico::grafico_comparar(ui, &itens);
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = &ui.ctx().clone();
        if self.bandeja.is_some()
            && self.ger.fechar_bandeja
            && ctx.input(|i| i.viewport().close_requested())
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            sistema::esconder(self.janela);
        }
        self.receber(ctx);
        self.topo(ui, ctx);
        let p = tema::paleta(ctx);
        egui::Panel::bottom("status")
            .frame(
                egui::Frame::new()
                    .fill(p.cartao)
                    .inner_margin(egui::Margin::symmetric(20, 4)),
            )
            .show(ui, |ui| {
                let t = match (&self.erro, self.carregando) {
                    (Some(e), _) => format!("erro: {e}"),
                    (None, true) => "carregando…".into(),
                    _ => self.status.clone(),
                };
                ui.label(RichText::new(t).size(13.0).color(p.fraco));
            });
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(p.fundo)
                    .inner_margin(egui::Margin::symmetric(20, 16)),
            )
            .show(ui, |ui| match self.aba {
                Aba::Produtos => self.produtos(ui, &p),
                Aba::Historico => self.historico(ui, ctx, &p),
                Aba::Comparar => self.comparar(ui, ctx, &p),
                Aba::Cadastro => self.aba_cadastro(ui, ctx, &p),
                Aba::Avisos => self.aba_avisos(ui, ctx, &p),
                Aba::Lojas => self.aba_lojas(ui, ctx, &p),
                Aba::Ajustes => self.aba_ajustes(ui, ctx, &p),
            });
    }
}

fn ler_vitrine(banco: &Path) -> Result<(Vec<Cartao>, Info), String> {
    let b = Banco::abrir(banco)?;
    let cartoes = b.vitrine(&modelo::desde_dias(DIAS_VITRINE))?;
    let info = Info {
        lojas: b.lojas()?.iter().filter(|l| l.ativa).count(),
        tem_local: b.local()?.is_some(),
    };
    Ok((cartoes, info))
}

fn pasta_fotos(banco: &Path) -> PathBuf {
    banco
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default()
        .join("fotos")
}

/// Extensao da foto pela URL (sem consulta); jpg se nao souber.
pub fn extensao(url: &str) -> &'static str {
    let caminho = url
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if caminho.ends_with(".png") {
        "png"
    } else if caminho.ends_with(".webp") {
        "webp"
    } else {
        "jpg"
    }
}

fn exportar_csv(banco: &Path, c: &Cartao, serie: &[PontoSerie]) -> Result<PathBuf, String> {
    let pasta = banco
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default()
        .join("exportados");
    std::fs::create_dir_all(&pasta).map_err(|e| e.to_string())?;
    let nome: String = c
        .nome
        .chars()
        .map(|ch| if ch.is_alphanumeric() { ch } else { '_' })
        .collect();
    let arq = pasta.join(format!(
        "{nome}-{}.csv",
        chrono::Local::now().format("%Y%m%d-%H%M")
    ));
    // BOM para o Excel abrir com acentos
    let mut t = String::from("\u{feff}");
    t.push_str(&modelo::csv(&c.nome, serie));
    std::fs::write(&arq, t).map_err(|e| e.to_string())?;
    Ok(arq)
}

/// Dica do icone da bandeja.
pub fn texto_dica(proxima: Option<i64>, nao_lidos: i64) -> String {
    let mut t = String::from("Monitor de Preços");
    if let Some(p) = proxima.and_then(|p| chrono::DateTime::from_timestamp(p, 0)) {
        let p = p.with_timezone(&chrono::Local);
        t.push_str(&format!("\npróxima checagem {}", p.format("%d/%m %H:%M")));
    }
    if nao_lidos > 0 {
        t.push_str(&format!("\n{nao_lidos} avisos não lidos"));
    }
    t
}

pub fn abrir(banco: PathBuf, bandeja: bool, unica: std::net::TcpListener) -> eframe::Result {
    let (rgba, n) = sistema::icone_rgba();
    let opcoes = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_visible(!bandeja)
            .with_icon(egui::IconData {
                rgba,
                width: n,
                height: n,
            })
            .with_title("Monitor de Preços")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([520.0, 400.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Monitor de Preços",
        opcoes,
        Box::new(move |cc| Ok(Box::new(App::novo(cc, banco, unica)))),
    )
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn extensao_da_foto() {
        assert_eq!(extensao("https://x/a.PNG?tr=w-200"), "png");
        assert_eq!(extensao("https://x/a.webp"), "webp");
        assert_eq!(extensao("https://x/a"), "jpg");
    }
}
