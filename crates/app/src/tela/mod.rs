//! A janela do app (fase 3): vitrine, historico e comparar, sobre o banco da fase 2.
//! Leituras do banco, fotos e checagem rodam em threads; a tela so recebe mensagens.

pub mod estatisticas;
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
    Estatisticas,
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
    /// Avisos pausados ate (unix); 0 = ligados.
    Pausa(i64),
    Estatisticas(Result<dados::Estatisticas, String>),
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
    pausado_ate: i64,
    /// Quadros em que a janela ainda deve ser escondida (inicio na bandeja: o eframe
    /// mostra a janela depois do primeiro quadro).
    esconder_quadros: u8,
    /// Posicao gravada por ultimo e a que esta esperando para gravar.
    geometria_salva: String,
    geometria_nova: Option<(String, std::time::Instant)>,
    /// Ultima exportacao (html, csv), para oferecer abrir.
    exportado: Option<(PathBuf, PathBuf)>,
    est: estatisticas::EstadoEst,
    iniciado: std::time::Instant,
}

/// Posicao fora de qualquer monitor (inicio escondido na bandeja).
const FORA: f32 = -32_000.0;

/// Valor guardado no banco: "x,y,largura,altura,maximizada" (pontos da tela).
pub const META_JANELA: &str = "janela";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Geometria {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub max: bool,
}

impl Geometria {
    pub fn ler(t: &str) -> Option<Geometria> {
        let v: Vec<&str> = t.split(',').collect();
        let n = |i: usize| {
            v.get(i)?
                .trim()
                .parse::<f32>()
                .ok()
                .filter(|x| x.is_finite())
        };
        let g = Geometria {
            x: n(0)?,
            y: n(1)?,
            w: n(2)?,
            h: n(3)?,
            max: v.get(4).map(|m| m.trim() == "1")?,
        };
        (g.w >= 200.0 && g.h >= 150.0).then_some(g)
    }

    pub fn gravar(&self) -> String {
        format!(
            "{:.0},{:.0},{:.0},{:.0},{}",
            self.x,
            self.y,
            self.w,
            self.h,
            u8::from(self.max)
        )
    }
}

/// Inicio do periodo da vitrine (minigraficos de 30 dias).
const DIAS_VITRINE: i64 = 30;

impl App {
    pub fn novo(
        cc: &eframe::CreationContext<'_>,
        banco: PathBuf,
        unica: std::net::TcpListener,
        bandeja_inicio: bool,
        geometria: String,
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
                crate::som::tocar(&crate::som::atual());
                let (tx, ctx) = (tx_n.clone(), ctx_n.clone());
                sistema::notificar(t, c, move || {
                    let _ = tx.send(Msg::AbrirAvisos);
                    sistema::mostrar(janela);
                    ctx.request_repaint();
                });
            },
        );
        let pedidos = std::sync::Mutex::new(agenda.tx.clone());
        let tx_b = std::sync::Mutex::new(tx.clone());
        let ctx_b = cc.egui_ctx.clone();
        let banco_b = banco.clone();
        let bandeja = sistema::Bandeja::criar(move |item| {
            let enviar = |p: Pedido| {
                if let Ok(t) = pedidos.lock() {
                    let _ = t.send(p);
                }
            };
            let pausa = |ate: i64| {
                crate::agenda::definir_pausa(&banco_b, ate);
                if let Ok(t) = tx_b.lock() {
                    let _ = t.send(Msg::Pausa(ate));
                }
            };
            match item {
                ItemBandeja::Abrir => sistema::mostrar(janela),
                ItemBandeja::Checar => enviar(Pedido::ChecarTudo),
                ItemBandeja::Pausar(Some(h)) => pausa(chrono::Local::now().timestamp() + h * 3600),
                ItemBandeja::Pausar(None) => pausa(i64::MAX),
                ItemBandeja::Ligar => pausa(0),
                ItemBandeja::Sair => {
                    crate::registro::gravar("app", "saiu pela bandeja");
                    std::process::exit(0)
                }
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
            pausado_ate: sistema::PAUSA_ATE.load(std::sync::atomic::Ordering::SeqCst),
            esconder_quadros: if bandeja_inicio { 3 } else { 0 },
            geometria_salva: geometria,
            geometria_nova: None,
            exportado: None,
            est: estatisticas::EstadoEst::default(),
            iniciado: std::time::Instant::now(),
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
                        Err(e) => {
                            crate::registro::erro(&format!("checagem: {e}"));
                            self.status = format!("erro na checagem: {e}")
                        }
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
                Msg::Estatisticas(r) => {
                    self.est.carregando = false;
                    self.est.dados = Some(r);
                }
                Msg::Pausa(ate) => {
                    self.pausado_ate = ate;
                    if let Some(b) = &self.bandeja {
                        b.atualizar();
                    }
                }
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
                        (Aba::Estatisticas, "Estatísticas"),
                    ] {
                        if aba == Aba::Estatisticas && !self.est.ligada {
                            continue;
                        }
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
            if ui
                .button("Exportar")
                .on_hover_text("grava o gráfico em .html e os pontos em .csv")
                .clicked()
            {
                let un = if self.por_unidade {
                    format!("R$/{}", unidade(&c).map(modelo::sigla).unwrap_or("un"))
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
                self.exportar(&c.nome, &un, &s, alvo);
            }
            ui.label(RichText::new(format!("{} checagens no período", serie.len())).color(p.fraco));
        });
        self.aviso_exportado(ui, p);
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
                self.exportar("Comparação", "R$ por unidade", &s, None);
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

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = &ui.ctx().clone();
        if self.esconder_quadros > 0 {
            self.esconder_quadros -= 1;
            sistema::esconder(self.janela);
            if self.esconder_quadros == 0 {
                // ja escondida: volta para o lugar salvo
                let g = Geometria::ler(&self.geometria_salva);
                let (x, y) = g.map_or((80.0, 60.0), |g| (g.x, g.y));
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(x, y)));
            }
            ctx.request_repaint();
        }
        self.vigiar_geometria(ctx);
        if self.pausado_ate > 0 && self.pausado_ate != i64::MAX {
            let agora = chrono::Local::now().timestamp();
            if agora >= self.pausado_ate {
                self.pausado_ate = 0;
                if let Some(b) = &self.bandeja {
                    b.atualizar();
                }
            } else {
                ctx.request_repaint_after(Duration::from_secs((self.pausado_ate - agora) as u64));
            }
        }
        if self.bandeja.is_some()
            && self.ger.fechar_bandeja
            && ctx.input(|i| i.viewport().close_requested())
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            sistema::esconder(self.janela);
        }
        self.receber(ctx);
        self.icone_aviso(ctx);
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
                ui.label(RichText::new(maiuscula(&t)).size(13.0).color(p.fraco));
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
                Aba::Estatisticas => self.aba_estatisticas(ui, ctx, &p),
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

/// Pontos de um produto em centavos (ou centavos por unidade) para exportar.
fn serie_exportar(c: &Cartao, serie: &[PontoSerie], por_un: bool) -> crate::exportar::Serie {
    crate::exportar::Serie {
        nome: c.nome.clone(),
        barcode: c.barcode.clone(),
        pontos: serie
            .iter()
            .map(|p| {
                let v = p.menor.and_then(|m| {
                    if por_un {
                        modelo::por_unidade(c, m)
                    } else {
                        Some(m)
                    }
                });
                (p.quando.clone(), v)
            })
            .collect(),
    }
}

impl App {
    fn exportar(
        &mut self,
        titulo: &str,
        unidade: &str,
        series: &[crate::exportar::Serie],
        alvo: Option<i64>,
    ) {
        use crate::exportar as ex;
        let agora = chrono::Local::now();
        let nome = format!(
            "{} {}.html",
            ex::nome_arquivo(titulo),
            agora.format("%Y-%m-%d %H%M")
        );
        let pasta =
            sistema::pasta_downloads().or_else(|| self.banco.parent().map(Path::to_path_buf));
        let Some(arq) = sistema::escolher_arquivo(
            self.janela,
            true,
            "Exportar gráfico (o .csv vai junto, com o mesmo nome)",
            &[("Página HTML", "*.html")],
            &nome,
            pasta.as_deref(),
        ) else {
            return;
        };
        let quando = agora.format("%Y-%m-%dT%H:%M").to_string();
        let r = ex::gravar(
            &arq,
            &ex::html(titulo, unidade, series, alvo, &quando),
            &ex::csv(series, unidade),
        );
        match r {
            Ok(par) => {
                crate::registro::gravar("exportar", &par.0.display().to_string());
                self.exportado = Some(par);
            }
            Err(e) => {
                crate::registro::erro(&format!("exportar: {e}"));
                self.status = format!("não foi possível exportar: {e}");
            }
        }
    }

    /// Faixa depois de exportar: abrir no navegador, abrir a pasta ou fechar.
    fn aviso_exportado(&mut self, ui: &mut egui::Ui, p: &tema::Paleta) {
        let Some((html, csv)) = self.exportado.clone() else {
            return;
        };
        let mut fechar = false;
        egui::Frame::new()
            .fill(p.cartao)
            .stroke(egui::Stroke::new(1.0, tema::VERDE))
            .corner_radius(6)
            .inner_margin(egui::Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "Exportado: {} e {}",
                            html.file_name().unwrap_or_default().to_string_lossy(),
                            csv.file_name().unwrap_or_default().to_string_lossy()
                        ))
                        .color(p.texto),
                    );
                    if ui.button("Abrir no navegador").clicked() {
                        sistema::abrir_pasta(&html);
                        fechar = true;
                    }
                    if ui.button("Abrir a pasta").clicked() {
                        if let Some(d) = html.parent() {
                            sistema::abrir_pasta(d);
                        }
                        fechar = true;
                    }
                    if ui.button("Fechar").clicked() {
                        fechar = true;
                    }
                });
            });
        if fechar {
            self.exportado = None;
        }
    }

    /// Grava posicao e tamanho da janela 1 s depois da ultima mudanca.
    fn vigiar_geometria(&mut self, ctx: &egui::Context) {
        let (fora, ret, max) = ctx.input(|i| {
            let v = i.viewport();
            (
                v.minimized.unwrap_or(false) || self.esconder_quadros > 0,
                v.outer_rect.zip(v.inner_rect),
                v.maximized.unwrap_or(false),
            )
        });
        let Some((externo, interno)) = ret else {
            return;
        };
        if fora || externo.min.x < FORA / 2.0 || externo.min.y < FORA / 2.0 {
            return;
        }
        // maximizada: guarda o tamanho normal anterior e so marca o "max"
        let anterior = Geometria::ler(&self.geometria_salva);
        let g = match (max, anterior) {
            (true, Some(a)) => Geometria { max: true, ..a },
            _ => Geometria {
                x: externo.min.x,
                y: externo.min.y,
                w: interno.width(),
                h: interno.height(),
                max,
            },
        };
        let t = g.gravar();
        if t == self.geometria_salva {
            self.geometria_nova = None;
            return;
        }
        match &self.geometria_nova {
            Some((n, desde)) if *n == t => {
                if desde.elapsed() >= Duration::from_secs(1) {
                    self.geometria_salva = t.clone();
                    self.geometria_nova = None;
                    let banco = self.banco.clone();
                    std::thread::spawn(move || {
                        if let Ok(b) = Banco::abrir(&banco) {
                            let _ = b.gravar_meta(META_JANELA, &t);
                        }
                    });
                } else {
                    ctx.request_repaint_after(Duration::from_millis(300));
                }
            }
            _ => {
                self.geometria_nova = Some((t, std::time::Instant::now()));
                ctx.request_repaint_after(Duration::from_millis(1100));
            }
        }
    }
}

/// Primeira letra maiuscula (frases da barra de estado).
pub fn maiuscula(t: &str) -> String {
    let mut c = t.chars();
    match c.next() {
        Some(p) => p.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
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
    // ajustes que valem antes da janela: log, som e onde a janela estava
    let meta = |b: &Banco, k: &str| b.meta(k).ok().flatten();
    let (log, som, geo, pausa) = match Banco::abrir(&banco) {
        Ok(b) => (
            meta(&b, crate::registro::META_LOG),
            meta(&b, crate::som::META_SOM),
            meta(&b, META_JANELA),
            crate::agenda::pausa_gravada(&b),
        ),
        Err(_) => (None, None, None, 0),
    };
    sistema::PAUSA_ATE.store(pausa, std::sync::atomic::Ordering::SeqCst);
    if log.as_deref() == Some("1") {
        crate::registro::configurar(banco.parent().map(Path::to_path_buf));
    }
    crate::som::definir(crate::som::Som::ler(som.as_deref()));
    crate::registro::gravar(
        "app",
        &format!(
            "iniciou {} ({})",
            env!("CARGO_PKG_VERSION"),
            if bandeja { "na bandeja" } else { "com janela" }
        ),
    );
    let geo_txt = geo.unwrap_or_default();
    let mut vp = egui::ViewportBuilder::default()
        .with_inner_size([1280.0, 800.0])
        .with_active(!bandeja);
    let geo = Geometria::ler(&geo_txt)
        .filter(|g| sistema::cabe_na_tela(g.x as i32, g.y as i32, g.w as i32, g.h as i32));
    if let Some(g) = geo {
        vp = vp.with_position([g.x, g.y]).with_inner_size([g.w, g.h]);
    }
    if bandeja {
        // o eframe mostra a janela depois do primeiro quadro: nasce fora da tela e
        // volta ao lugar ja escondida; maximiza so quando for aberta pela bandeja
        vp = vp.with_position([FORA, FORA]);
        sistema::MAXIMIZAR_AO_MOSTRAR.store(
            geo.is_some_and(|g| g.max),
            std::sync::atomic::Ordering::SeqCst,
        );
    } else if let Some(g) = geo {
        vp = vp.with_maximized(g.max);
    }
    let opcoes = eframe::NativeOptions {
        viewport: vp
            .with_visible(!bandeja)
            .with_icon(egui::IconData {
                rgba,
                width: n,
                height: n,
            })
            .with_title("Monitor de Preços")
            .with_min_inner_size([520.0, 400.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Monitor de Preços",
        opcoes,
        Box::new(move |cc| Ok(Box::new(App::novo(cc, banco, unica, bandeja, geo_txt)))),
    )
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn primeira_maiuscula() {
        assert_eq!(maiuscula("checagem às 11:00"), "Checagem às 11:00");
        assert_eq!(maiuscula("érro"), "Érro");
        assert_eq!(maiuscula(""), "");
    }

    #[test]
    fn geometria_vai_e_volta() {
        let g = Geometria {
            x: -1200.0,
            y: 40.0,
            w: 1100.0,
            h: 700.0,
            max: true,
        };
        assert_eq!(Geometria::ler(&g.gravar()), Some(g));
        assert_eq!(Geometria::ler("1,2,3"), None);
        assert_eq!(Geometria::ler("0,0,50,50,0"), None, "pequena demais");
        assert_eq!(Geometria::ler("x,0,800,600,0"), None);
    }

    #[test]
    fn extensao_da_foto() {
        assert_eq!(extensao("https://x/a.PNG?tr=w-200"), "png");
        assert_eq!(extensao("https://x/a.webp"), "webp");
        assert_eq!(extensao("https://x/a"), "jpg");
    }
}
