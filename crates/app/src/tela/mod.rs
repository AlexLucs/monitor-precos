//! A janela do app (fase 3): vitrine, historico e comparar, sobre o banco da fase 2.
//! Leituras do banco, fotos e checagem rodam em threads; a tela so recebe mensagens.

mod campo;
mod disco;
pub mod estatisticas;
pub mod formulario;
pub mod gerenciar;
pub mod historico;
pub mod modelo;
mod paineis;
mod pecas;
mod sobre;
pub mod tema;
pub mod vitrine;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use dados::{Banco, Cartao, PontoSerie};
use eframe::egui::{self, Color32, RichText};

use crate::agenda::{Agenda, Evento, Pedido};
use crate::sistema::{self, ItemBandeja};
use modelo::{Filtro, Ordem, filtrar, ordenar, unidade};
use nucleo::valores::{Escala, Unidade, contar};
use pecas::Icone;
use tema::{AMARELO, AZUL, ETIQUETA_TEXTO, Tema, negrito};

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
    Sobre,
}

/// O menu, na ordem: acompanhar, cadastrar e o resto.
const MENU: [&[(Aba, Icone, &str)]; 3] = [
    &[
        (Aba::Produtos, Icone::Produtos, "Produtos"),
        (Aba::Historico, Icone::Historico, "Histórico"),
        (Aba::Comparar, Icone::Comparar, "Comparar"),
        (Aba::Avisos, Icone::Avisos, "Avisos"),
    ],
    &[
        (Aba::Cadastro, Icone::Cadastro, "Cadastro"),
        (Aba::Lojas, Icone::Lojas, "Lojas"),
    ],
    &[
        (Aba::Estatisticas, Icone::Estatisticas, "Estatísticas"),
        (Aba::Ajustes, Icone::Ajustes, "Ajustes"),
        (Aba::Sobre, Icone::Sobre, "Sobre"),
    ],
];

/// Abaixo desta largura de janela o menu mostra so os icones.
const LARGURA_MENU_CHEIO: f32 = 900.0;

/// Altura de cada item do menu para os nove, as duas divisas e o tema caberem.
fn altura_item(livre: f32) -> f32 {
    ((livre - 2.0 * 15.0 - 36.0) / 9.0 - 2.0).clamp(18.0, 36.0)
}

struct Info {
    lojas: usize,
    tem_local: bool,
}

/// Serie de cada produto e quantos pontos ficaram de fora por estarem em outra unidade.
type Series = (HashMap<String, Vec<PontoSerie>>, HashMap<String, usize>);

enum Msg {
    Vitrine(Result<(Vec<Cartao>, Info), String>),
    Series(u64, Result<Series, String>),
    Lojas(u64, Result<Option<dados::PrecosLojas>, String>),
    Foto(String, String),
    /// Foto que nao baixou: tenta de novo na proxima leitura da vitrine.
    FotoFalhou(String),
    Disco(disco::Disco),
    Exportado(Result<(PathBuf, PathBuf), String>),
    Ger(gerenciar::MsgG),
    Agenda(crate::agenda::Evento),
    AbrirAvisos,
    /// Avisos pausados ate (unix); 0 = ligados.
    Pausa(i64),
    Estatisticas(Result<Box<estatisticas::Pacote>, String>),
}

pub struct App {
    banco: PathBuf,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    aba: Aba,
    tema: Tema,
    busca: String,
    ordem: Ordem,
    filtro: Filtro,
    cartoes: Vec<Cartao>,
    info: Option<Info>,
    carregando: bool,
    erro: Option<String>,
    checando: bool,
    status: String,
    /// Detalhes da ultima checagem (passar o mouse no status).
    status_dica: Option<String>,
    fotos: HashMap<String, String>,
    fotos_pedidas: HashSet<String>,
    selecionado: Option<String>,
    periodo: i64,
    por_unidade: bool,
    series: HashMap<String, Vec<PontoSerie>>,
    fora_da_base: HashMap<String, usize>,
    pedido_series: u64,
    chave_series: (Vec<String>, i64),
    /// Precos por loja do produto aberto no historico.
    lojas_prod: Option<dados::PrecosLojas>,
    pedido_lojas: u64,
    chave_lojas: Option<(String, Option<i64>)>,
    /// Leitura do grafico que falhou: quando tentar de novo.
    tentar_em: Option<std::time::Instant>,
    comparar: Vec<String>,
    /// Ponto marcado no grafico do Historico ou de Comparar.
    marca: Option<historico::Marca>,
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
    disco: disco::EstadoDisco,
    /// Janela na tela: nem minimizada, nem escondida na bandeja.
    visivel: bool,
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

/// Canto da janela gravado; sem ele (ou num monitor que saiu), perto do canto da tela.
fn lugar(geometria: &str) -> (f32, f32) {
    Geometria::ler(geometria)
        .filter(|g| sistema::cabe_na_tela(g.x as i32, g.y as i32, g.w as i32, g.h as i32))
        .map_or((80.0, 60.0), |g| (g.x, g.y))
}

/// Clique na notificacao ou no "Entendi": estes avisos param de se repetir.
fn confirmar_avisos(banco: PathBuf, ids: Vec<i64>) {
    std::thread::spawn(move || {
        match Banco::abrir(&banco).and_then(|mut b| b.confirmar_avisos(&ids)) {
            Ok(()) => crate::registro::gravar("avisos", &format!("{} confirmados", ids.len())),
            Err(e) => crate::registro::erro(&format!("confirmar avisos: {e}")),
        }
    });
}

/// Inicio do periodo da vitrine (minigraficos de 30 dias).
const DIAS_VITRINE: i64 = 30;

impl App {
    pub fn novo(
        cc: &eframe::CreationContext<'_>,
        banco: PathBuf,
        unica: Option<std::net::TcpListener>,
        bandeja_inicio: bool,
        geometria: String,
    ) -> App {
        tema::instalar(&cc.egui_ctx);
        egui_extras::install_image_loaders(&cc.egui_ctx);
        Tema::Claro.aplicar(&cc.egui_ctx);
        let (tx, rx) = channel();
        let janela = sistema::janela(cc);
        let ctx = cc.egui_ctx.clone();
        if let Some(unica) = unica {
            sistema::ouvir_instancias(unica, move || {
                sistema::mostrar(janela);
                ctx.request_repaint();
            });
        }
        let (tx_a, ctx_a) = (tx.clone(), cc.egui_ctx.clone());
        let (tx_n, ctx_n) = (tx.clone(), cc.egui_ctx.clone());
        let banco_n = banco.clone();
        let agenda = Agenda::iniciar(
            banco.clone(),
            move |e| {
                let _ = tx_a.send(Msg::Agenda(e));
                ctx_a.request_repaint();
            },
            move |t, c, ids| {
                crate::som::tocar(&crate::som::atual());
                let (tx, ctx) = (tx_n.clone(), ctx_n.clone());
                let (banco, ids) = (banco_n.clone(), ids.to_vec());
                sistema::notificar(t, c, Some("Entendi"), move |botao| {
                    confirmar_avisos(banco.clone(), ids.clone());
                    if botao {
                        return;
                    }
                    let _ = tx.send(Msg::AbrirAvisos);
                    sistema::mostrar(janela);
                    ctx.request_repaint();
                })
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
        });
        let (bandeja, status) = match bandeja {
            Ok(b) => (Some(b), String::new()),
            Err(e) => {
                crate::registro::erro(&format!("ícone da bandeja: {e}"));
                (None, "o ícone da bandeja não pôde ser criado".to_string())
            }
        };
        // sem o icone nao haveria como abrir a janela: ela aparece mesmo no inicio
        // escondido (nasceu fora da tela)
        let esconder = bandeja_inicio && bandeja.is_some();
        if bandeja_inicio && !esconder {
            let (x, y) = lugar(&geometria);
            let ctx = &cc.egui_ctx;
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(x, y)));
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        }
        let mut app = App {
            banco,
            tx,
            rx,
            aba: Aba::Produtos,
            tema: Tema::Claro,
            busca: String::new(),
            ordem: Ordem::Desconto,
            filtro: Filtro::Todos,
            cartoes: Vec::new(),
            info: None,
            carregando: false,
            erro: None,
            checando: false,
            status,
            status_dica: None,
            fotos: HashMap::new(),
            fotos_pedidas: HashSet::new(),
            selecionado: None,
            periodo: 30,
            por_unidade: false,
            series: HashMap::new(),
            fora_da_base: HashMap::new(),
            pedido_series: 0,
            chave_series: (Vec::new(), 0),
            lojas_prod: None,
            pedido_lojas: 0,
            chave_lojas: None,
            tentar_em: None,
            comparar: Vec::new(),
            marca: None,
            ger: gerenciar::Gerenciar::default(),
            agenda,
            janela,
            bandeja,
            proxima: None,
            pausado_ate: sistema::PAUSA_ATE.load(std::sync::atomic::Ordering::SeqCst),
            esconder_quadros: if esconder { 3 } else { 0 },
            geometria_salva: geometria,
            geometria_nova: None,
            exportado: None,
            est: estatisticas::EstadoEst::default(),
            disco: disco::EstadoDisco::default(),
            visivel: !bandeja_inicio,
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

    /// Uma leitura do grafico que falhou (banco ocupado, por exemplo) e pedida de novo
    /// depois de alguns segundos, nao a cada quadro.
    fn tentar_de_novo(&mut self, ctx: &egui::Context) {
        let Some(t) = self.tentar_em else {
            return;
        };
        let agora = std::time::Instant::now();
        if agora >= t {
            self.tentar_em = None;
            self.chave_series = (Vec::new(), 0);
            self.chave_lojas = None;
        } else {
            ctx.request_repaint_after(t - agora);
        }
    }

    fn pedir_series(&mut self, ctx: &egui::Context, bcs: Vec<String>) {
        self.tentar_de_novo(ctx);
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
                let (mut m, mut fora) = (HashMap::new(), HashMap::new());
                for bc in bcs {
                    let mut s = b.serie(&bc, &desde)?;
                    fora.insert(bc.clone(), modelo::so_mesma_base(&mut s));
                    m.insert(bc, s);
                }
                Ok((m, fora))
            })();
            let _ = tx.send(Msg::Series(id, r));
            ctx.request_repaint();
        });
    }

    /// Pede os precos por loja de um produto (checagem None = a ultima).
    fn pedir_lojas(&mut self, ctx: &egui::Context, bc: &str, checagem: Option<i64>) {
        let chave = Some((bc.to_string(), checagem));
        if self.chave_lojas == chave {
            return;
        }
        // outro produto: some a lista antiga ate a nova chegar
        if self.chave_lojas.as_ref().is_none_or(|(b, _)| b != bc) {
            self.lojas_prod = None;
        }
        self.chave_lojas = chave;
        self.pedido_lojas += 1;
        let (id, tx, banco, ctx, bc) = (
            self.pedido_lojas,
            self.tx.clone(),
            self.banco.clone(),
            ctx.clone(),
            bc.to_string(),
        );
        std::thread::spawn(move || {
            let r = Banco::abrir(&banco).and_then(|b| b.precos_lojas(&bc, checagem));
            let _ = tx.send(Msg::Lojas(id, r));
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
            // o codigo vira nome de arquivo: so digitos
            .filter(|c| nucleo::valores::codigo_valido(&c.barcode))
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
                // o nome leva um resumo da URL: foto nova no site = arquivo novo no cache
                let nome = format!("{bc}-{:016x}.{ext}", nucleo::valores::fnv1a(&url));
                let arquivo = pasta.join(&nome);
                let bytes = match std::fs::read(&arquivo) {
                    Ok(b) => b,
                    Err(_) => {
                        match cliente.baixar(&url, 3 * 1024 * 1024, Duration::from_secs(15)) {
                            Ok(b) => {
                                let _ = std::fs::create_dir_all(&pasta);
                                apagar_fotos_antigas(&pasta, &bc, &nome);
                                guardar_foto(&arquivo, &b);
                                b
                            }
                            Err(_) => {
                                let _ = tx.send(Msg::FotoFalhou(bc));
                                continue;
                            }
                        }
                    }
                };
                let uri = format!("bytes://foto/{nome}");
                ctx.include_bytes(uri.clone(), bytes);
                let _ = tx.send(Msg::Foto(bc, uri));
                ctx.request_repaint();
            }
        });
    }

    fn receber(&mut self, ctx: &egui::Context) {
        // varias mensagens juntas pedem uma leitura so do banco
        let mut recarregar = false;
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Vitrine(Ok((c, info))) => {
                    self.cartoes = c;
                    self.info = Some(info);
                    self.carregando = false;
                    self.erro = None;
                    self.chave_series = (Vec::new(), 0);
                    self.chave_lojas = None;
                    // produto pausado ou removido sai da comparacao
                    let cartoes = &self.cartoes;
                    self.comparar
                        .retain(|b| cartoes.iter().any(|c| &c.barcode == b));
                    self.pedir_fotos(ctx);
                }
                Msg::Vitrine(Err(e)) => {
                    self.carregando = false;
                    self.erro = Some(e);
                }
                Msg::Series(id, r) if id == self.pedido_series => match r {
                    Ok((s, fora)) => {
                        self.series = s;
                        self.fora_da_base = fora;
                        self.erro = None;
                    }
                    Err(e) => self.falha_leitura(e),
                },
                Msg::Series(..) => {}
                Msg::Lojas(id, r) if id == self.pedido_lojas => match r {
                    Ok(l) => self.lojas_prod = l,
                    Err(e) => self.falha_leitura(e),
                },
                Msg::Lojas(..) => {}
                Msg::Agenda(Evento::Checando(b)) => {
                    self.checando = b;
                    if b {
                        self.status = "checando os preços…".into();
                    }
                }
                Msg::Agenda(Evento::Checagem(r)) => {
                    match r {
                        Ok(t) => {
                            self.status = t.curto();
                            self.status_dica = Some(t.dica());
                        }
                        Err(e) => {
                            crate::registro::erro(&format!("checagem: {e}"));
                            self.status = format!("erro na checagem: {e}")
                        }
                    }
                    recarregar = true;
                }
                Msg::Agenda(Evento::Recado(t)) => {
                    self.status = t;
                    self.status_dica = None;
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
                    // pedido antigo (periodo ou dia mudou no meio): pede de novo
                    let atual = r.as_ref().is_ok_and(|k| {
                        k.dias == self.est.dias() && k.dia.as_ref().map(|d| d.0) == self.est.dia
                    });
                    if !atual {
                        self.est.pedido_em = None;
                    }
                    if r.is_err() || atual || self.est.dados.is_none() {
                        self.est.dados = Some(r);
                    }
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
                Msg::FotoFalhou(bc) => {
                    self.fotos_pedidas.remove(&bc);
                }
                Msg::Disco(d) => self.disco.chegou(d),
                Msg::Exportado(Ok(par)) => {
                    crate::registro::gravar("exportar", &par.0.display().to_string());
                    self.status = "gráfico exportado".into();
                    self.status_dica = None;
                    self.exportado = Some(par);
                }
                Msg::Exportado(Err(e)) => {
                    crate::registro::erro(&format!("exportar: {e}"));
                    self.status = format!("não foi possível exportar: {e}");
                    self.status_dica = None;
                }
                Msg::Ger(m) => recarregar |= self.receber_ger(ctx, m),
            }
        }
        if recarregar {
            self.carregar(ctx);
            self.carregar_ger(ctx);
        }
    }

    fn falha_leitura(&mut self, e: String) {
        self.erro = Some(e);
        self.tentar_em = Some(std::time::Instant::now() + Duration::from_secs(5));
    }

    /// Menu lateral: checar, as telas em tres grupos e o tema. Em janela estreita fica so
    /// com os icones; em janela baixa as linhas encolhem para caber tudo.
    fn menu_lateral(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: &tema::Paleta) {
        let estreito = ctx.content_rect().width() < LARGURA_MENU_CHEIO;
        let largura = if estreito { 60.0 } else { 208.0 };
        egui::Panel::left(if estreito { "menu_icones" } else { "menu" })
            .resizable(false)
            .show_separator_line(false)
            .exact_size(largura)
            .frame(
                egui::Frame::new()
                    .fill(p.menu)
                    .inner_margin(egui::Margin::symmetric(if estreito { 9 } else { 12 }, 12)),
            )
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                if !estreito {
                    ui.horizontal(|ui| {
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new("Monitor de Preços")
                                .font(negrito(18.0))
                                .color(Color32::WHITE),
                        );
                    });
                    ui.add_space(8.0);
                }
                self.botao_checar(ui, ctx, estreito);
                if !estreito {
                    self.aviso_versao(ui);
                }
                ui.add_space(8.0);
                let h = altura_item(ui.available_height());
                for (i, grupo) in MENU.iter().enumerate() {
                    if i > 0 {
                        let (r, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 13.0),
                            egui::Sense::hover(),
                        );
                        ui.painter().hline(
                            r.shrink2(egui::vec2(8.0, 0.0)).x_range(),
                            r.center().y,
                            egui::Stroke::new(1.0, Color32::from_white_alpha(70)),
                        );
                    }
                    for (aba, icone, nome) in grupo.iter() {
                        self.item_menu(ui, p, (*aba, *icone, nome), h, estreito);
                    }
                }
                self.escolha_tema(ui, ctx, p, estreito);
            });
    }

    fn botao_checar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, estreito: bool) {
        let texto = if self.checando {
            "Checando…"
        } else {
            "Checar agora"
        };
        let (r, resp) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), 38.0),
            if self.checando {
                egui::Sense::hover()
            } else {
                egui::Sense::click()
            },
        );
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, !self.checando, texto));
        let fundo = if self.checando {
            Color32::from_white_alpha(170)
        } else if resp.hovered() || resp.has_focus() {
            Color32::from_rgb(0xE1, 0xE9, 0xFB)
        } else {
            Color32::WHITE
        };
        ui.painter().rect_filled(r, 6.0, fundo);
        if !estreito {
            ui.painter().text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                texto,
                negrito(14.5),
                AZUL,
            );
        } else if self.checando {
            egui::Spinner::new().color(AZUL).paint_at(
                ui,
                egui::Rect::from_center_size(r.center(), egui::vec2(20.0, 20.0)),
            );
        } else {
            let q = egui::Rect::from_center_size(r.center(), egui::vec2(20.0, 20.0));
            pecas::icone(ui.painter(), q, Icone::Checar, AZUL);
        }
        let resp = if estreito {
            resp.on_hover_text(texto)
        } else {
            resp
        };
        if resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            self.checar_agora(ctx);
        }
    }

    /// "Versao x disponivel": abre a tela Sobre ja com a pergunta.
    fn aviso_versao(&mut self, ui: &mut egui::Ui) {
        let Some(n) = &self.ger.novidade else {
            return;
        };
        ui.add_space(4.0);
        let b = egui::Button::new(
            RichText::new(format!("Versão {} disponível", n.versao))
                .font(negrito(13.0))
                .color(ETIQUETA_TEXTO),
        )
        .fill(AMARELO)
        .min_size(egui::vec2(ui.available_width(), 30.0));
        if ui
            .add(b)
            .on_hover_text("abre a tela Sobre para atualizar")
            .clicked()
        {
            self.aba = Aba::Sobre;
            self.ger.perguntar_atualizacao = true;
            self.ger.erro_atualizacao = None;
        }
    }

    fn item_menu(
        &mut self,
        ui: &mut egui::Ui,
        p: &tema::Paleta,
        (aba, icone, nome): (Aba, Icone, &str),
        h: f32,
        estreito: bool,
    ) {
        let ativo = self.aba == aba;
        let (r, resp) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), h), egui::Sense::click());
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, ativo, nome));
        let pt = ui.painter();
        if ativo {
            pt.rect_filled(r, 6.0, p.menu_aberto);
        } else if resp.hovered() || resp.has_focus() {
            pt.rect_filled(r, 6.0, Color32::from_white_alpha(28));
        }
        let lado = 19.0_f32.min(h - 4.0);
        let x = if estreito {
            r.center().x
        } else {
            r.left() + 20.0
        };
        let q = egui::Rect::from_center_size(egui::pos2(x, r.center().y), egui::Vec2::splat(lado));
        pecas::icone(pt, q, icone, Color32::WHITE);
        if !estreito {
            let fonte = if ativo {
                negrito(14.5)
            } else {
                egui::FontId::proportional(14.5)
            };
            pt.text(
                egui::pos2(r.left() + 40.0, r.center().y),
                egui::Align2::LEFT_CENTER,
                nome,
                fonte,
                Color32::WHITE,
            );
        }
        // etiqueta amarela: avisos nao lidos ou versao nova (janela estreita)
        let selo = match aba {
            Aba::Avisos if self.ger.nao_lidos > 99 => "99+".to_string(),
            Aba::Avisos if self.ger.nao_lidos > 0 => self.ger.nao_lidos.to_string(),
            Aba::Sobre if estreito && self.ger.novidade.is_some() => "1".to_string(),
            _ => String::new(),
        };
        if !selo.is_empty() {
            let g = pt.layout_no_wrap(
                selo,
                negrito(if estreito { 10.5 } else { 12.0 }),
                ETIQUETA_TEXTO,
            );
            let tam = g.size() + egui::vec2(if estreito { 7.0 } else { 12.0 }, 2.0);
            let tam = egui::vec2(tam.x.max(tam.y), tam.y);
            let centro = if estreito {
                r.center() + egui::vec2(11.0, -8.0)
            } else {
                egui::pos2(r.right() - 10.0 - tam.x / 2.0, r.center().y)
            };
            let s = egui::Rect::from_center_size(centro, tam);
            pt.rect_filled(s, tam.y / 2.0, AMARELO);
            pt.galley(s.center() - g.size() / 2.0, g, ETIQUETA_TEXTO);
        }
        let resp = if estreito {
            resp.on_hover_text(nome)
        } else {
            resp
        };
        if resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            self.aba = aba;
        }
    }

    /// Tema no pe do menu: claro, escuro e automatico (na janela estreita, um botao que
    /// alterna os tres).
    fn escolha_tema(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        p: &tema::Paleta,
        estreito: bool,
    ) {
        let sobra = ui.available_height() - 30.0;
        ui.add_space(sobra.max(0.0));
        let mut novo = None;
        let desenha = |ui: &mut egui::Ui, t: Tema, w: f32, marcado: bool| {
            let (r, resp) = ui.allocate_exact_size(egui::vec2(w, 28.0), egui::Sense::click());
            resp.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::RadioButton, true, marcado, t.texto())
            });
            let pt = ui.painter();
            if marcado {
                pt.rect_filled(r, 5.0, p.menu_aberto);
            } else if resp.hovered() || resp.has_focus() {
                pt.rect_filled(r, 5.0, Color32::from_white_alpha(28));
            }
            let q = egui::Rect::from_center_size(r.center(), egui::Vec2::splat(17.0));
            match t {
                Tema::Claro => pecas::icone(pt, q, Icone::Sol, Color32::WHITE),
                Tema::Escuro => pecas::icone(pt, q, Icone::Lua, Color32::WHITE),
                Tema::Automatico => {
                    pt.text(
                        r.center(),
                        egui::Align2::CENTER_CENTER,
                        "Auto",
                        egui::FontId::proportional(13.0),
                        Color32::WHITE,
                    );
                }
            }
            resp.on_hover_text(format!("tema: {}", t.texto().to_lowercase()))
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
        };
        if estreito {
            let w = ui.available_width();
            if desenha(ui, self.tema, w, false) {
                let i = Tema::TODOS
                    .iter()
                    .position(|t| *t == self.tema)
                    .unwrap_or(0);
                novo = Some(Tema::TODOS[(i + 1) % Tema::TODOS.len()]);
            }
        } else {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let w = (ui.available_width() - 8.0) / 3.0;
                for t in Tema::TODOS {
                    if desenha(ui, t, w, self.tema == t) && self.tema != t {
                        novo = Some(t);
                    }
                }
            });
        }
        if let Some(t) = novo {
            self.tema = t;
            t.aplicar(ctx);
            self.gravar_tema(ctx, t);
        }
    }
}

impl eframe::App for App {
    /// Roda tambem com a janela minimizada: o aviso, a dica da bandeja e o fim de uma
    /// atualizacao nao esperam alguem abrir a janela.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.receber(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = &ui.ctx().clone();
        campo::limpar_colagens(ctx);
        self.visivel = sistema::visivel(self.janela)
            && !ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        self.vigiar_disco(ctx);
        if self.esconder_quadros > 0 {
            self.esconder_quadros -= 1;
            sistema::esconder(self.janela);
            if self.esconder_quadros == 0 {
                // ja escondida: volta para o lugar salvo
                let (x, y) = lugar(&self.geometria_salva);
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
        self.icone_aviso(ctx);
        let p = tema::paleta(ctx);
        self.menu_lateral(ui, ctx, &p);
        egui::Panel::bottom("status")
            .frame(
                egui::Frame::new()
                    .fill(p.cartao)
                    .inner_margin(egui::Margin::symmetric(24, 4)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // esquerda: o que esta acontecendo ou o resultado da ultima checagem
                    if self.checando {
                        ui.spinner();
                    }
                    let t = match (&self.erro, self.carregando) {
                        (Some(e), _) => format!("erro: {e}"),
                        (None, true) => "carregando…".into(),
                        _ if self.status.is_empty() => ultima_checagem(&self.cartoes),
                        _ => self.status.clone(),
                    };
                    let r = ui.label(RichText::new(maiuscula(&t)).size(13.0).color(p.fraco));
                    if let Some(d) = &self.status_dica
                        && !self.checando
                    {
                        r.on_hover_text(d);
                    }
                    // direita, fixa: proxima checagem e pausa dos avisos
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let agora = chrono::Local::now().timestamp();
                        let mut dir = crate::agenda::texto_proxima(self.proxima, agora);
                        if self.pausado_ate > agora {
                            dir = format!(
                                "avisos {} · {dir}",
                                crate::agenda::texto_pausa(self.pausado_ate)
                            );
                        }
                        ui.label(RichText::new(dir).size(13.0).color(p.fraco));
                    });
                });
                // a contagem "proxima em N min" anda sozinha
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs(30));
            });
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(p.fundo)
                    .inner_margin(egui::Margin::symmetric(24, 18)),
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
                Aba::Sobre => self.aba_sobre(ui, &p),
            });
    }
}

/// Area que vai da posicao atual ate a borda direita da janela (passa por cima da
/// margem do painel), para a barra de rolagem ficar no extremo direito do app.
/// `folga_baixo`: altura deixada livre embaixo (botoes depois da lista).
pub(super) fn ate_a_borda<R>(
    ui: &mut egui::Ui,
    folga_baixo: f32,
    f: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let mut r = ui.available_rect_before_wrap();
    r.max.x = ui.ctx().content_rect().right();
    r.max.y = (r.max.y - folga_baixo).max(r.min.y + 60.0);
    let mut clip = ui.clip_rect();
    clip.max.x = r.max.x;
    ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
        ui.set_clip_rect(clip);
        f(ui)
    })
    .inner
}

/// Espaco no fim de cada linha para o texto nao ficar sob a barra de rolagem.
pub(super) const FOLGA_BARRA: f32 = 18.0;

fn ler_vitrine(banco: &Path) -> Result<(Vec<Cartao>, Info), String> {
    let b = Banco::abrir(banco)?;
    let mut cartoes = b.vitrine(&modelo::desde_dias(DIAS_VITRINE))?;
    let geral = b
        .meta(crate::agenda::META_INTERVALO)?
        .and_then(|v| v.parse().ok())
        .unwrap_or(formulario::INTERVALO_PADRAO);
    let agora = modelo::agora_dias();
    for c in &mut cartoes {
        modelo::so_mesma_base(&mut c.serie);
        c.media = modelo::media(c, agora);
        c.intervalo_min.get_or_insert(geral);
    }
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

/// Grava por inteiro ou nada: um arquivo cortado no meio ficaria no cache para sempre.
fn guardar_foto(arquivo: &Path, dados: &[u8]) {
    let tmp = arquivo.with_extension("tmp");
    if std::fs::write(&tmp, dados).is_err() || std::fs::rename(&tmp, arquivo).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// Apaga do cache as fotos anteriores do produto (`<bc>.<ext>` ou `<bc>-<resumo>.<ext>`).
fn apagar_fotos_antigas(pasta: &Path, bc: &str, atual: &str) {
    let Ok(lista) = std::fs::read_dir(pasta) else {
        return;
    };
    for e in lista.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        let do_produto = n
            .strip_prefix(bc)
            .is_some_and(|r| r.starts_with('.') || r.starts_with('-'));
        if do_produto && n != atual {
            let _ = std::fs::remove_file(e.path());
        }
    }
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

/// Pontos de um produto em centavos (na escala `esc`, se houver) para exportar.
fn serie_exportar(c: &Cartao, serie: &[PontoSerie], esc: Option<Escala>) -> crate::exportar::Serie {
    crate::exportar::Serie {
        nome: c.nome.clone(),
        barcode: c.barcode.clone(),
        pontos: serie
            .iter()
            .map(|p| {
                let v = p.menor.and_then(|m| match esc {
                    Some(e) => modelo::por_escala(c, m, e),
                    None => Some(m),
                });
                (p.quando.clone(), v, p.sem_produto)
            })
            .collect(),
    }
}

impl App {
    fn exportar(
        &mut self,
        ctx: &egui::Context,
        titulo: &str,
        unidade: &str,
        series: &[crate::exportar::Serie],
        alvo: Option<i64>,
    ) {
        use crate::exportar as ex;
        let agora = chrono::Local::now();
        let carimbo = agora.format(ex::FORMATO_CARIMBO).to_string();
        let nome = format!("{} {carimbo}.html", ex::nome_arquivo(titulo));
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
        let html = ex::html(titulo, unidade, series, alvo, &quando);
        let csv = ex::csv(series, unidade);
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Exportado(ex::gravar(&arq, &carimbo, &html, &csv)));
            ctx.request_repaint();
        });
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
                        if let Err(e) =
                            Banco::abrir(&banco).and_then(|b| b.gravar_meta(META_JANELA, &t))
                        {
                            crate::registro::erro(&format!("gravar posição da janela: {e}"));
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

/// Status antes da primeira checagem desta sessao: hora da mais recente gravada.
fn ultima_checagem(cartoes: &[Cartao]) -> String {
    cartoes
        .iter()
        .filter_map(|c| c.quando.as_deref())
        .max()
        .map(|q| format!("última checagem {}", modelo::data_curta(q)))
        .unwrap_or_default()
}

/// Dica do icone da bandeja.
pub fn texto_dica(proxima: Option<i64>, nao_lidos: i64) -> String {
    let mut t = String::from("Monitor de Preços");
    if let Some(p) = proxima.and_then(|p| chrono::DateTime::from_timestamp(p, 0)) {
        let p = p.with_timezone(&chrono::Local);
        t.push_str(&format!("\npróxima checagem {}", p.format("%d/%m %H:%M")));
    }
    if nao_lidos > 0 {
        let n = usize::try_from(nao_lidos).unwrap_or(0);
        t.push_str(&format!(
            "\n{}",
            contar(n, "aviso não lido", "avisos não lidos")
        ));
    }
    t
}

pub fn abrir(
    banco: PathBuf,
    bandeja: bool,
    unica: Option<std::net::TcpListener>,
) -> eframe::Result {
    let (rgba, n) = sistema::icone_rgba();
    // ajustes que valem antes da janela: log, som e onde a janela estava
    let meta = |b: &Banco, k: &str| b.meta(k).ok().flatten();
    let pasta_sons = banco
        .parent()
        .map(|d| d.join(crate::som::PASTA))
        .unwrap_or_else(|| PathBuf::from(crate::som::PASTA));
    let (log, som, volume, geo, pausa) = match Banco::abrir(&banco) {
        Ok(b) => {
            let mut som = crate::som::Som::ler(meta(&b, crate::som::META_SOM).as_deref());
            // som escolhido antes da 0.5.0 (fora da pasta): passa a usar uma copia
            if let Some(novo) = crate::som::trazer_para_pasta(&pasta_sons, &som)
                && b.gravar_meta(crate::som::META_SOM, &novo.gravar()).is_ok()
            {
                som = novo;
            }
            (
                meta(&b, crate::registro::META_LOG),
                som,
                meta(&b, crate::som::META_VOLUME),
                meta(&b, META_JANELA),
                crate::agenda::pausa_gravada(&b),
            )
        }
        Err(_) => (None, crate::som::Som::Beep, None, None, 0),
    };
    sistema::PAUSA_ATE.store(pausa, std::sync::atomic::Ordering::SeqCst);
    if log.as_deref() == Some("1") {
        crate::registro::configurar(banco.parent().map(Path::to_path_buf));
    }
    crate::som::definir(som);
    crate::som::definir_volume(crate::som::ler_volume(volume.as_deref()));
    crate::registro::gravar(
        "app",
        &format!(
            "iniciou {} ({})",
            env!("CARGO_PKG_VERSION"),
            if bandeja { "na bandeja" } else { "com janela" }
        ),
    );
    std::thread::spawn(|| crate::atualizacao::limpar_instaladores(&std::env::temp_dir()));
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
    fn menu_tem_todas_as_telas_e_cabe_na_janela_minima() {
        let n: usize = MENU.iter().map(|g| g.len()).sum();
        assert_eq!(n, 9);
        // janela minima (400) sem margens, titulo, botao e aviso de versao
        let livre = 400.0 - 24.0 - 34.0 - 40.0 - 38.0 - 10.0;
        let usado = 9.0 * (altura_item(livre) + 2.0) + 30.0 + 36.0;
        assert!(usado <= livre + 0.5, "{usado} > {livre}");
        assert_eq!(altura_item(700.0), 36.0);
    }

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
