//! Fase 4: cadastro de produtos, lojas, avisos e ajustes pela janela.
//! Rede e banco rodam em threads; cada gravacao recarrega a vitrine e estas abas.

use std::path::Path;
use std::time::{Duration, Instant};

use crate::atualizacao::{META_PROCURAR, Novidade};
use dados::{AvisoDb, Banco, LojaDb, LojaGerenciar, ProdutoDb, ProdutoGerenciar};
use eframe::egui::{self, Color32, RichText};
use mateus::candidatos::{Busca, Candidato, buscar_candidatos};
use mateus::constantes::API_BASE;
use mateus::http::Cliente;
use nucleo::valores::{normalizar, reais};

use super::formulario::{
    AVISO_PADRAO, INTERVALO_PADRAO, Tempo, UnidadeTempo, ler_medida, ler_preco, nome_limpo,
    texto_intervalo, texto_medida, texto_preco, validar_intervalo,
};
use super::tema::{AZUL, Paleta, Tema, VERDE, VERMELHO, negrito};
use super::{Aba, App, Msg};

/// Chaves dos ajustes na tabela meta.
/// Largura da primeira coluna dos Ajustes (as duas grades alinham).
const COL_AJUSTES: f32 = 200.0;

pub const META_TEMA: &str = "tema";
pub const META_CEP: &str = "cep";
pub const META_INTERVALO: &str = "intervalo_geral_min";
pub const META_AVISO: &str = "intervalo_avisos_min";
pub const META_FECHAR: &str = "fechar_para_bandeja";
pub const META_AVISOS_LIGADOS: &str = crate::agenda::META_AVISOS_LIGADOS;
/// Marca que o "iniciar com o Windows" padrao (ligado) ja foi aplicado uma vez.
const META_INICIO: &str = "inicio_configurado";

/// Grupos da API oferecidos na aba Lojas (GRUPOS_LOJAS do Python).
const GRUPOS_LOJAS: [&str; 2] = ["Mercado", "Food Service"];
const PRAZO_BUSCA: Duration = Duration::from_secs(40);
const LIMITE_AVISOS: i64 = 500;

pub struct Ajustes {
    pub tema: Option<String>,
    pub cep: Option<String>,
    pub intervalo: i64,
    pub aviso: i64,
    pub fechar: bool,
    pub avisos_ligados: bool,
    pub inicio_configurado: bool,
    pub procurar: bool,
}

pub struct Dados {
    produtos: Vec<ProdutoGerenciar>,
    lojas: Vec<LojaGerenciar>,
    avisos: Vec<AvisoDb>,
    nao_lidos: i64,
    ajustes: Ajustes,
}

pub enum MsgG {
    Dados(Result<Dados, String>),
    Busca(u64, Busca),
    LojasApi(Result<(Vec<LojaGerenciar>, Vec<String>), String>),
    Feito(Result<String, String>),
    /// Resultado da procura (true = pedida pela pessoa, mostra "ja esta na ultima").
    Atualizacao(Result<Option<Novidade>, String>, bool),
    /// Download/troca terminou: Ok = sair para a versao nova abrir.
    Aplicada(Result<(), String>),
}

/// Formulario de produto (novo, vindo de um candidato, ou edicao).
struct Edicao {
    novo: bool,
    barcode: String,
    nome: String,
    medida: String,
    alvo: String,
    /// None = usa o intervalo geral.
    intervalo: Option<Tempo>,
    ativo: bool,
    foto: Option<String>,
    por_loja: Vec<(String, Option<i64>)>,
    granel: bool,
    erro: Option<String>,
}

struct Remocao {
    barcode: String,
    nome: String,
    apagar: bool,
}

#[derive(Default)]
pub struct Gerenciar {
    produtos: Vec<ProdutoGerenciar>,
    lojas_db: Vec<LojaGerenciar>,
    avisos: Vec<AvisoDb>,
    pub nao_lidos: i64,
    carregado: bool,
    tema_lido: bool,
    // produtos
    termo: String,
    buscando: bool,
    pedido_busca: u64,
    busca: Option<Busca>,
    edicao: Option<Edicao>,
    remocao: Option<Remocao>,
    // lojas
    lojas: Vec<LojaGerenciar>,
    ids_api: Vec<String>,
    lojas_alteradas: bool,
    cep: String,
    buscando_lojas: bool,
    // avisos
    /// Avisos: por padrao so os nao lidos; true mostra tambem os lidos.
    mostrar_todos: bool,
    // ajustes
    cep_salvo: Option<String>,
    intervalo: Tempo,
    aviso: Tempo,
    erro_ajustes: Option<String>,
    pub fechar_bandeja: bool,
    /// Ajustes de tempo: ultimo valor salvo, ultimo visto e quando mudou.
    salvo: (i64, i64),
    visto: (i64, i64),
    mudou_em: f64,
    msg_em: Option<f64>,
    pub novidade: Option<Novidade>,
    procurando: bool,
    atualizando: bool,
    procurar_auto: bool,
    procura_iniciada: bool,
    avisos_ligados: bool,
    inicia_windows: bool,
    // operacoes
    gravando: bool,
    msg: Option<Result<String, String>>,
}

fn grupo_aceito(g: &str) -> bool {
    GRUPOS_LOJAS.iter().any(|x| normalizar(x) == normalizar(g))
}

fn ler_dados(banco: &Path) -> Result<Dados, String> {
    let b = Banco::abrir(banco)?;
    let num = |chave: &str, padrao: i64| -> Result<i64, String> {
        Ok(b.meta(chave)?
            .and_then(|v| v.parse().ok())
            .unwrap_or(padrao))
    };
    Ok(Dados {
        produtos: b.produtos_gerenciar()?,
        lojas: b.lojas_gerenciar()?,
        avisos: b.avisos(false, LIMITE_AVISOS)?,
        nao_lidos: b.nao_lidos()?,
        ajustes: Ajustes {
            tema: b.meta(META_TEMA)?,
            cep: b.meta(META_CEP)?,
            intervalo: num(META_INTERVALO, INTERVALO_PADRAO)?,
            aviso: num(META_AVISO, AVISO_PADRAO)?,
            fechar: b.meta(META_FECHAR)?.as_deref() != Some("0"),
            avisos_ligados: b.meta(META_AVISOS_LIGADOS)?.as_deref() != Some("0"),
            inicio_configurado: b.meta(META_INICIO)?.is_some(),
            procurar: b.meta(META_PROCURAR)?.as_deref() != Some("0"),
        },
    })
}

/// Grava um ajuste e registra no log.
fn gravar_ajuste(b: &Banco, chave: &str, valor: &str) -> Result<(), String> {
    crate::registro::ajuste(chave, valor);
    b.gravar_meta(chave, valor)
}

/// Lojas da API para o CEP (ou o local salvo, se o CEP vier vazio). Grava o local e o CEP.
fn buscar_lojas(banco: &Path, cep: &str) -> Result<(Vec<LojaGerenciar>, Vec<String>), String> {
    let b = Banco::abrir(banco)?;
    let local = if cep.trim().is_empty() {
        b.local()?
            .ok_or("informe o CEP para buscar as lojas da sua região")?
    } else {
        let cep = mateus::cep::normalizar_cep(cep)?;
        let l = mateus::cep::local_por_cep(mateus::cep::API_CEP, &cep)?;
        let l = dados::Local {
            latitude: l.latitude,
            longitude: l.longitude,
            codigo_ibge: l.codigo_ibge,
        };
        b.salvar_local(&l)?;
        gravar_ajuste(&b, META_CEP, &cep)?;
        l
    };
    let local = mateus::lojas::Local {
        latitude: local.latitude,
        longitude: local.longitude,
        codigo_ibge: local.codigo_ibge,
    };
    let cliente = Cliente::novo(API_BASE);
    let api = mateus::lojas::lojas_api(&cliente, &local, Instant::now() + PRAZO_BUSCA)
        .ok_or("a lista de lojas não respondeu; tente de novo")?;
    let ids = api.iter().map(|l| l.id.clone()).collect();
    let mut lojas: Vec<LojaGerenciar> = api
        .into_iter()
        .filter(|l| grupo_aceito(&l.grupo))
        .map(|l| LojaGerenciar {
            loja: LojaDb {
                market_id: l.id,
                nome: nome_limpo(&l.nome),
                ativa: false,
                ext: l.ext,
            },
            disponivel: true,
            distancia: l.distancia,
        })
        .collect();
    lojas.sort_by(|a, b| {
        a.distancia
            .unwrap_or(f64::MAX)
            .total_cmp(&b.distancia.unwrap_or(f64::MAX))
    });
    Ok((lojas, ids))
}

/// Junta a lista atual (monitoradas primeiro, na ordem) com as lojas da API.
/// Loja que a API nao trouxe fica, marcada indisponivel.
fn juntar(atual: &[LojaGerenciar], api: Vec<LojaGerenciar>, ids: &[String]) -> Vec<LojaGerenciar> {
    let mut lista: Vec<LojaGerenciar> = atual
        .iter()
        .map(|l| {
            let mut l = l.clone();
            l.disponivel = ids.contains(&l.loja.market_id);
            if let Some(a) = api.iter().find(|a| a.loja.market_id == l.loja.market_id) {
                l.distancia = a.distancia;
                l.loja.ext = a.loja.ext.clone().or(l.loja.ext);
            }
            l
        })
        .collect();
    for a in api {
        if !lista.iter().any(|l| l.loja.market_id == a.loja.market_id) {
            lista.push(a);
        }
    }
    lista
}

fn faixa(precos: &[i64]) -> String {
    match (precos.iter().min(), precos.iter().max()) {
        (Some(a), Some(b)) if a == b => format!("R$ {}", reais(*a)),
        (Some(a), Some(b)) => format!("R$ {} a {}", reais(*a), reais(*b)),
        _ => "sem estoque".into(),
    }
}

impl App {
    pub(super) fn carregar_ger(&mut self, ctx: &egui::Context) {
        let (tx, banco, ctx) = (self.tx.clone(), self.banco.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Ger(MsgG::Dados(ler_dados(&banco))));
            ctx.request_repaint();
        });
    }

    /// Grava no banco numa thread; ao terminar recarrega a vitrine e as abas de gerenciar.
    fn executar<F>(&mut self, ctx: &egui::Context, f: F)
    where
        F: FnOnce(&mut Banco) -> Result<String, String> + Send + 'static,
    {
        self.ger.gravando = true;
        let (tx, banco, ctx) = (self.tx.clone(), self.banco.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = Banco::abrir(&banco).and_then(|mut b| f(&mut b));
            let _ = tx.send(Msg::Ger(MsgG::Feito(r)));
            ctx.request_repaint();
        });
    }

    pub(super) fn gravar_tema(&mut self, ctx: &egui::Context, t: Tema) {
        let v = t.texto().to_string();
        self.executar(ctx, move |b| {
            gravar_ajuste(b, META_TEMA, &v).map(|_| "ajustes salvos".to_string())
        });
    }

    pub(super) fn receber_ger(&mut self, ctx: &egui::Context, m: MsgG) {
        let g = &mut self.ger;
        match m {
            MsgG::Dados(Ok(d)) => {
                g.produtos = d.produtos;
                g.lojas_db = d.lojas;
                g.avisos = d.avisos;
                g.nao_lidos = d.nao_lidos;
                if !g.lojas_alteradas {
                    g.lojas = g.lojas_db.clone();
                }
                g.cep_salvo = d.ajustes.cep.clone();
                if !g.carregado {
                    g.cep = d.ajustes.cep.unwrap_or_default();
                    g.intervalo = Tempo::de_min(d.ajustes.intervalo);
                    g.aviso = Tempo::de_min(d.ajustes.aviso);
                    g.salvo = (d.ajustes.intervalo, d.ajustes.aviso);
                    g.visto = g.salvo;
                }
                g.fechar_bandeja = d.ajustes.fechar;
                g.procurar_auto = d.ajustes.procurar;
                g.avisos_ligados = d.ajustes.avisos_ligados;
                if !g.carregado {
                    // padrao: iniciar com o Windows ligado, aplicado so na primeira vez
                    if !d.ajustes.inicio_configurado && cfg!(windows) {
                        let _ = crate::sistema::definir_inicio(true);
                        let (banco, _) = (self.banco.clone(), ());
                        std::thread::spawn(move || {
                            if let Ok(b) = Banco::abrir(&banco) {
                                let _ = gravar_ajuste(&b, META_INICIO, "1");
                            }
                        });
                    }
                    self.ger.inicia_windows = crate::sistema::inicia_com_windows();
                }
                if !self.ger.procura_iniciada {
                    self.ger.procura_iniciada = true;
                    if d.ajustes.procurar {
                        let (tx, ctx) = (self.tx.clone(), ctx.clone());
                        std::thread::spawn(move || {
                            loop {
                                let r = crate::atualizacao::procurar();
                                if tx.send(Msg::Ger(MsgG::Atualizacao(r, false))).is_err() {
                                    return;
                                }
                                ctx.request_repaint();
                                std::thread::sleep(std::time::Duration::from_secs(24 * 3600));
                            }
                        });
                    }
                }
                let g = &mut self.ger;
                g.carregado = true;
                if !g.tema_lido {
                    g.tema_lido = true;
                    if let Some(t) = Tema::TODOS
                        .into_iter()
                        .find(|t| Some(t.texto()) == d.ajustes.tema.as_deref())
                    {
                        self.tema = t;
                        t.aplicar(ctx);
                    }
                }
            }
            MsgG::Dados(Err(e)) => g.msg = Some(Err(e)),
            MsgG::Busca(id, b) if id == g.pedido_busca => {
                g.buscando = false;
                g.busca = Some(b);
            }
            MsgG::Busca(..) => {}
            MsgG::LojasApi(r) => {
                g.buscando_lojas = false;
                match r {
                    Ok((api, ids)) => {
                        let n = api.len();
                        g.lojas = juntar(&g.lojas, api, &ids);
                        g.ids_api = ids;
                        g.lojas_alteradas = true;
                        g.msg = Some(Ok(format!(
                            "{n} lojas encontradas para o local; marque as que quer monitorar e salve"
                        )));
                    }
                    Err(e) => g.msg = Some(Err(e)),
                }
            }
            MsgG::Atualizacao(r, pedida) => {
                g.procurando = false;
                match r {
                    Ok(Some(n)) => {
                        // avisa no Windows uma vez por versao nova
                        let avisar = g.novidade.as_ref().map(|a| &a.versao) != Some(&n.versao);
                        if avisar && !pedida {
                            crate::sistema::notificar(
                                "Atualização disponível",
                                &format!(
                                    "Monitor de Preços {} — abra Ajustes para atualizar",
                                    n.versao
                                ),
                                || {},
                            );
                        }
                        g.novidade = Some(n);
                    }
                    Ok(None) if pedida => {
                        g.msg = Some(Ok("você já está na versão mais nova".into()));
                        g.msg_em = None;
                    }
                    Ok(None) => {}
                    Err(e) if pedida => g.msg = Some(Err(format!("não consegui procurar: {e}"))),
                    Err(_) => {}
                }
            }
            MsgG::Aplicada(r) => {
                g.atualizando = false;
                match r {
                    Ok(()) => std::process::exit(0),
                    Err(e) => g.msg = Some(Err(format!("atualização falhou: {e}"))),
                }
            }
            MsgG::Feito(r) => {
                g.gravando = false;
                match r {
                    Ok(t) if t.is_empty() => {}
                    r => {
                        g.msg = Some(r);
                        g.msg_em = None;
                    }
                }
                self.carregar(ctx);
                self.carregar_ger(ctx);
                self.acordar_agenda();
            }
        }
    }

    /// Aviso de "salvo" ou erro: icone no canto inferior direito da janela.
    /// Sucesso (check verde) some sozinho em 2 s; erro (exclamacao vermelha) fica ate o
    /// clique, que mostra o texto completo.
    pub(super) fn icone_aviso(&mut self, ctx: &egui::Context) {
        const DURA: f64 = 2.0;
        let t = ctx.input(|i| i.time);
        match (&self.ger.msg, self.ger.msg_em) {
            (Some(Ok(_)), None) => self.ger.msg_em = Some(t),
            (Some(Ok(_)), Some(desde)) if t - desde > DURA => {
                self.ger.msg = None;
                self.ger.msg_em = None;
            }
            (None, Some(_)) | (Some(Err(_)), Some(_)) => self.ger.msg_em = None,
            _ => {}
        }
        let Some(m) = self.ger.msg.clone() else {
            return;
        };
        let (texto, erro) = match &m {
            Ok(t) => (t.clone(), false),
            Err(e) => (e.clone(), true),
        };
        // some aos poucos no ultimo meio segundo
        let alfa = match self.ger.msg_em {
            Some(desde) if !erro => ((DURA - (t - desde)) / 0.5).clamp(0.0, 1.0) as f32,
            _ => 1.0,
        };
        if !erro {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        let cor = if erro { VERMELHO } else { VERDE }.gamma_multiply(alfa);
        let branco = Color32::WHITE.gamma_multiply(alfa);
        let mut fechar = false;
        egui::Area::new(egui::Id::unique("icone_aviso"))
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-18.0, -40.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let (r, resp) =
                    ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::click());
                let pt = ui.painter();
                let c = r.center();
                pt.circle_filled(c, 17.0, cor);
                let traco = egui::Stroke::new(3.0, branco);
                if erro {
                    pt.line_segment([c + egui::vec2(0.0, -9.0), c + egui::vec2(0.0, 3.0)], traco);
                    pt.circle_filled(c + egui::vec2(0.0, 9.0), 2.0, branco);
                } else {
                    pt.line_segment(
                        [c + egui::vec2(-8.0, 0.0), c + egui::vec2(-2.5, 6.0)],
                        traco,
                    );
                    pt.line_segment(
                        [c + egui::vec2(-2.5, 6.0), c + egui::vec2(8.0, -6.0)],
                        traco,
                    );
                }
                let resp = resp.on_hover_text(&texto);
                if erro {
                    let id = egui::Id::unique("icone_aviso_aberto");
                    if resp.clicked() {
                        ui.ctx().data_mut(|d| {
                            let v = d.get_temp::<bool>(id).unwrap_or(false);
                            d.insert_temp(id, !v)
                        });
                    }
                    if ui.ctx().data(|d| d.get_temp::<bool>(id)).unwrap_or(false) {
                        egui::Area::new(egui::Id::unique("icone_aviso_texto"))
                            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-18.0, -84.0))
                            .order(egui::Order::Tooltip)
                            .show(ui.ctx(), |ui| {
                                egui::Frame::popup(ui.style()).show(ui, |ui| {
                                    ui.set_max_width(420.0);
                                    ui.label(RichText::new(&texto).color(VERMELHO));
                                    if ui.button("Ok").clicked() {
                                        fechar = true;
                                        ui.ctx().data_mut(|d| d.insert_temp(id, false));
                                    }
                                });
                            });
                    }
                }
            });
        if fechar {
            self.ger.msg = None;
        }
    }

    // ---------------------------------------------------------------- produtos

    pub(super) fn aba_cadastro(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: &Paleta) {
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
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.ger.termo)
                    .hint_text("ex.: coca zero 2l  ou  7894900701517")
                    .desired_width(360.0),
            );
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
                let lojas = ativas.clone();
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
                                                ativas.len()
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
        if let Some(c) = escolhido {
            self.ger.edicao = Some(Edicao {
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
            });
        }
        ui.add_space(12.0);
        ui.label(
            RichText::new(format!("Na lista ({})", self.ger.produtos.len()))
                .font(negrito(16.0))
                .color(p.texto),
        );
        ui.add_space(4.0);
        let n = self.ger.produtos.len();
        let mut acao: Option<(usize, &'static str)> = None;
        egui::ScrollArea::vertical()
            .id_salt("lista_cad")
            .auto_shrink(false)
            .show(ui, |ui| {
                egui::Grid::new("grade_cad")
                    .striped(true)
                    .spacing([14.0, 6.0])
                    .show(ui, |ui| {
                        for h in [
                            "Ordem",
                            "Ativo",
                            "Produto",
                            "Medida",
                            "Alvo",
                            "Intervalo",
                            "Checagens",
                            "",
                        ] {
                            ui.label(RichText::new(h).strong().color(p.fraco));
                        }
                        ui.end_row();
                        for (i, g) in self.ger.produtos.iter().enumerate() {
                            ui.horizontal(|ui| {
                                if ui
                                    .add_enabled(i > 0, egui::Button::new("▲").small())
                                    .on_hover_text("subir")
                                    .clicked()
                                {
                                    acao = Some((i, "subir"));
                                }
                                if ui
                                    .add_enabled(i + 1 < n, egui::Button::new("▼").small())
                                    .on_hover_text("descer")
                                    .clicked()
                                {
                                    acao = Some((i, "descer"));
                                }
                            });
                            let mut ativo = g.produto.ativo;
                            if ui
                                .checkbox(&mut ativo, "")
                                .on_hover_text("desmarque para pausar")
                                .changed()
                            {
                                acao = Some((i, "ativo"));
                            }
                            let cor = if g.produto.ativo { p.texto } else { p.fraco };
                            ui.label(RichText::new(&g.produto.nome).color(cor));
                            ui.label(
                                RichText::new(
                                    g.produto
                                        .medida
                                        .as_ref()
                                        .map(texto_medida)
                                        .unwrap_or("—".into()),
                                )
                                .color(p.fraco),
                            );
                            ui.label(
                                RichText::new(
                                    g.produto
                                        .alvo
                                        .map(|a| format!("R$ {}", reais(a)))
                                        .unwrap_or("—".into()),
                                )
                                .color(p.fraco),
                            );
                            ui.label(
                                RichText::new(
                                    g.intervalo_min
                                        .map(texto_intervalo)
                                        .unwrap_or("geral".into()),
                                )
                                .color(p.fraco),
                            );
                            ui.label(RichText::new(g.checagens.to_string()).color(p.fraco));
                            ui.horizontal(|ui| {
                                if ui.button("Editar").clicked() {
                                    acao = Some((i, "editar"));
                                }
                                if ui
                                    .button(RichText::new("Remover").color(VERMELHO))
                                    .clicked()
                                {
                                    acao = Some((i, "remover"));
                                }
                            });
                            ui.end_row();
                        }
                    });
                if n == 0 {
                    ui.label(RichText::new("nenhum produto ainda").color(p.fraco));
                }
            });
        if let Some((i, a)) = acao
            && let Some(g) = self.ger.produtos.get(i).cloned()
        {
            let bc = g.produto.barcode.clone();
            match a {
                "subir" | "descer" => {
                    let d = if a == "subir" { -1 } else { 1 };
                    self.executar(ctx, move |b| b.mover_produto(&bc, d).map(|_| String::new()));
                }
                "ativo" => {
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
                "editar" => {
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
                _ => {
                    self.ger.remocao = Some(Remocao {
                        barcode: bc,
                        nome: g.produto.nome.clone(),
                        apagar: true,
                    });
                }
            }
        }
        self.janela_edicao(ctx, p);
        self.janela_remocao(ctx, p);
    }

    fn janela_edicao(&mut self, ctx: &egui::Context, p: &Paleta) {
        let Some(e) = &mut self.ger.edicao else {
            return;
        };
        let lojas: Vec<(String, Option<i64>)> = e
            .por_loja
            .iter()
            .map(|(id, pr)| (id.clone(), *pr))
            .collect();
        let nomes: Vec<String> = lojas.iter().map(|(id, _)| id.clone()).collect();
        let nomes: Vec<String> = nomes
            .iter()
            .map(|id| {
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
                    ui.add(egui::TextEdit::singleline(&mut e.nome).desired_width(320.0));
                    ui.end_row();
                    ui.label("Medida");
                    ui.add(
                        egui::TextEdit::singleline(&mut e.medida)
                            .hint_text("ex.: 2 L, 500 g, 12 un")
                            .desired_width(160.0),
                    );
                    ui.end_row();
                    ui.label("Alvo (R$)");
                    ui.add(
                        egui::TextEdit::singleline(&mut e.alvo)
                            .hint_text("opcional, ex.: 7,99")
                            .desired_width(160.0),
                    );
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

    fn janela_remocao(&mut self, ctx: &egui::Context, p: &Paleta) {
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
                    "O histórico some de vez e não pode ser recuperado."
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

    // ---------------------------------------------------------------- lojas

    pub(super) fn aba_lojas(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: &Paleta) {
        ui.label(RichText::new("Lojas").font(negrito(20.0)).color(p.texto));
        ui.label(
            RichText::new(
                "Informe o CEP para ver as lojas da sua região. Marque as que quer monitorar e \
                 use as setas para a ordem.",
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
                        ui.label(RichText::new("disponível").color(VERDE));
                    } else {
                        ui.label(RichText::new("indisponível").color(VERMELHO))
                            .on_hover_text("a lista de lojas não trouxe esta loja para o local; ela fica guardada");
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

    pub(super) fn aba_avisos(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: &Paleta) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Avisos").font(negrito(20.0)).color(p.texto));
            ui.label(RichText::new(format!("{} não lidos", self.ger.nao_lidos)).color(p.fraco));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(
                        self.ger.nao_lidos > 0,
                        egui::Button::new("Marcar todos como lidos"),
                    )
                    .clicked()
                {
                    self.executar(ctx, |b| b.marcar_lido(None).map(|_| String::new()));
                }
                let t = if self.ger.mostrar_todos {
                    "Só não lidos"
                } else {
                    "Mostrar todos"
                };
                if ui.button(t).clicked() {
                    self.ger.mostrar_todos = !self.ger.mostrar_todos;
                }
            });
        });
        ui.add_space(8.0);
        let mut abrir: Option<(i64, String, bool)> = None;
        let mut ler: Option<i64> = None;
        egui::ScrollArea::vertical()
            .id_salt("avisos")
            .auto_shrink(false)
            .show(ui, |ui| {
                let lista = self
                    .ger
                    .avisos
                    .iter()
                    .filter(|a| self.ger.mostrar_todos || !a.lido);
                let mut algum = false;
                for a in lista {
                    algum = true;
                    egui::Frame::new()
                        .fill(p.cartao)
                        .stroke(egui::Stroke::new(1.0, if a.lido { p.borda } else { AZUL }))
                        .corner_radius(8)
                        .inner_margin(10)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let cor = match (a.anterior, a.novo) {
                                    (Some(x), Some(y)) if y < x => VERDE,
                                    (Some(x), Some(y)) if y > x => VERMELHO,
                                    _ => p.texto,
                                };
                                let r = ui.add(
                                    egui::Label::new(
                                        RichText::new(&a.nome).font(negrito(14.0)).color(cor),
                                    )
                                    .sense(egui::Sense::click()),
                                );
                                if r.on_hover_text("abrir o histórico").clicked() {
                                    abrir = Some((a.id, a.barcode.clone(), a.lido));
                                }
                                ui.label(
                                    RichText::new(super::modelo::data_curta(&a.quando))
                                        .color(p.fraco),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if !a.lido && ui.button("Marcar como lido").clicked() {
                                            ler = Some(a.id);
                                        }
                                    },
                                );
                            });
                            ui.label(RichText::new(&a.texto).color(if a.lido {
                                p.fraco
                            } else {
                                p.texto
                            }));
                        });
                    ui.add_space(6.0);
                }
                if !algum {
                    ui.label(RichText::new("nenhum aviso").color(p.fraco));
                }
            });
        if let Some(id) = ler {
            self.executar(ctx, move |b| b.marcar_lido(Some(id)).map(|_| String::new()));
        }
        if let Some((id, bc, lido)) = abrir {
            if !lido {
                self.executar(ctx, move |b| b.marcar_lido(Some(id)).map(|_| String::new()));
            }
            self.selecionado = Some(bc);
            self.aba = Aba::Historico;
        }
    }

    // ---------------------------------------------------------------- ajustes

    /// Estado da pausa (a mesma da bandeja) e como pausar ou religar.
    fn linha_pausa(&mut self, ui: &mut egui::Ui) {
        let agora = chrono::Local::now().timestamp();
        let ate = crate::sistema::PAUSA_ATE.load(std::sync::atomic::Ordering::SeqCst);
        let pausado = crate::sistema::pausado(agora);
        let mut novo: Option<i64> = None;
        ui.horizontal(|ui| {
            if pausado {
                ui.label(
                    RichText::new(format!("avisos {}", crate::agenda::texto_pausa(ate)))
                        .color(super::tema::LARANJA),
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

    /// Escolha do alerta sonoro: desligado, beep do Windows ou um arquivo.
    fn linha_som(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        use crate::som::{EXTENSOES, META_SOM, Som};
        let atual = crate::som::atual();
        let mut novo: Option<Som> = None;
        ui.horizontal(|ui| {
            let texto = match &atual {
                Som::Desligado => "desligado".to_string(),
                Som::Beep => "beep do Windows".to_string(),
                Som::Arquivo(p) => p
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| p.display().to_string()),
            };
            egui::ComboBox::from_id_salt("som")
                .selected_text(texto)
                .width(200.0)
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
                    if ui.selectable_label(false, "escolher arquivo…").clicked() {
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
                            novo = Some(Som::Arquivo(p));
                        }
                    }
                });
            if ui
                .add_enabled(atual != Som::Desligado, egui::Button::new("▶ Testar"))
                .clicked()
            {
                crate::som::tocar(&atual);
            }
        });
        if let Some(s) = novo
            && s != atual
        {
            let v = s.gravar();
            crate::som::definir(s);
            self.executar(ctx, move |b| {
                gravar_ajuste(b, META_SOM, &v).map(|_| "ajustes salvos".to_string())
            });
        }
    }

    pub(super) fn aba_ajustes(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: &Paleta) {
        egui::ScrollArea::vertical()
            .id_salt("ajustes_rolagem")
            .auto_shrink(false)
            .show(ui, |ui| self.ajustes_conteudo(ui, ctx, p));
    }

    fn ajustes_conteudo(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: &Paleta) {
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
                ui.label("Avisos do Windows");
                if ui
                    .checkbox(&mut self.ger.avisos_ligados, "ligados")
                    .changed()
                {
                    let v = if self.ger.avisos_ligados { "1" } else { "0" };
                    self.executar(ctx, move |b| {
                        gravar_ajuste(b, META_AVISOS_LIGADOS, v)
                            .map(|_| "ajustes salvos".to_string())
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
                ui.label("Iniciar com o Windows");
                // confere o registro sempre: pode ter mudado fora do app
                self.ger.inicia_windows = crate::sistema::inicia_com_windows();
                let mut quer = self.ger.inicia_windows;
                if ui
                    .add_enabled(
                        cfg!(windows),
                        egui::Checkbox::new(&mut quer, "abrir na bandeja ao ligar o PC"),
                    )
                    .changed()
                {
                    let r = crate::sistema::definir_inicio(quer);
                    let agora = crate::sistema::inicia_com_windows();
                    self.ger.inicia_windows = agora;
                    crate::registro::ajuste("iniciar_com_windows", if agora { "1" } else { "0" });
                    self.ger.msg = Some(match (r, agora == quer) {
                        (Err(e), _) => Err(format!("Iniciar com o Windows: {e}")),
                        (Ok(()), false) => {
                            Err("Iniciar com o Windows: o registro não aceitou a mudança"
                                .to_string())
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
                    RichText::new("conferido no registro do Windows a cada vez").color(p.fraco),
                );
                ui.end_row();
                ui.label("Pausa dos avisos");
                self.linha_pausa(ui);
                ui.label("");
                ui.end_row();
                ui.label("Alerta sonoro");
                self.linha_som(ui, ctx);
                ui.label(RichText::new("toca junto com os avisos do Windows").color(p.fraco));
                ui.end_row();
                ui.label("Estatísticas");
                if ui
                    .checkbox(&mut self.est.ligada, "mostrar a aba Estatísticas")
                    .changed()
                    && !self.est.ligada
                    && self.aba == Aba::Estatisticas
                {
                    self.aba = Aba::Ajustes;
                }
                ui.label(
                    RichText::new("volta a ficar desligada quando o app reinicia").color(p.fraco),
                );
                ui.end_row();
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
                        if arq.exists() && ui.link("abrir").clicked() {
                            crate::sistema::abrir_pasta(&arq);
                        }
                    }
                });
                ui.end_row();
            });
        ui.add_space(6.0);
        ui.label(
            RichText::new(match self.proxima {
                Some(t) => format!(
                    "Próxima checagem automática: {}",
                    super::texto_dica(Some(t), 0)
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
        // salva sozinho: 0,7 s depois da ultima mudanca, com o mouse solto
        let atual = (self.ger.intervalo.minutos(), self.ger.aviso.minutos());
        let agora = ctx.input(|i| i.time);
        if self.ger.carregado && atual != self.ger.visto {
            self.ger.visto = atual;
            self.ger.mudou_em = agora;
        }
        if self.ger.carregado && atual != self.ger.salvo {
            let solto = !ctx.input(|i| i.pointer.any_down());
            if solto && agora - self.ger.mudou_em > 0.7 && !self.ger.gravando {
                let (iv, av) = atual;
                let ok = validar_intervalo(iv).and_then(|iv| {
                    if (0..=1440).contains(&av) {
                        Ok((iv, av))
                    } else {
                        Err("o tempo entre avisos vai de 0 a 1 dia".to_string())
                    }
                });
                self.ger.salvo = atual;
                match ok {
                    Ok((iv, av)) => {
                        self.ger.erro_ajustes = None;
                        self.executar(ctx, move |b| {
                            gravar_ajuste(b, META_INTERVALO, &iv.to_string())?;
                            gravar_ajuste(b, META_AVISO, &av.to_string())?;
                            Ok("ajustes salvos".into())
                        });
                    }
                    Err(e) => self.ger.erro_ajustes = Some(e),
                }
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(300));
            }
        }
        self.sobre(ui, p);
    }

    fn sobre(&mut self, ui: &mut egui::Ui, p: &Paleta) {
        ui.add_space(24.0);
        ui.separator();
        ui.label(RichText::new("Sobre").font(negrito(16.0)).color(p.texto));
        ui.add_space(4.0);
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
                    if crate::banco::instalado() {
                        " (instalado)"
                    } else {
                        " (portátil)"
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
                            self.ger.atualizando = true;
                            let (tx, ctx) = (self.tx.clone(), ui.ctx().clone());
                            std::thread::spawn(move || {
                                let r = crate::atualizacao::aplicar(&n);
                                let _ = tx.send(Msg::Ger(MsgG::Aplicada(r)));
                                ctx.request_repaint();
                            });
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

/// Campo de tempo: numero (arraste ou digite) + unidade (minutos, horas, dias).
fn campo_tempo(ui: &mut egui::Ui, id: &str, t: &mut Tempo) {
    ui.horizontal(|ui| {
        let max = match t.unidade {
            UnidadeTempo::Min => 59 * 24 * 30,
            UnidadeTempo::H => 24 * 30,
            UnidadeTempo::D => 30,
        };
        ui.add(
            egui::DragValue::new(&mut t.valor)
                .range(0..=max)
                .speed(0.2)
                .min_decimals(0)
                .max_decimals(0),
        );
        egui::ComboBox::from_id_salt(id)
            .width(90.0)
            .selected_text(t.unidade.texto())
            .show_ui(ui, |ui| {
                for u in UnidadeTempo::TODAS {
                    ui.selectable_value(&mut t.unidade, u, u.texto());
                }
            });
    });
}

#[cfg(test)]
mod testes {
    use super::*;

    fn lg(id: &str, ativa: bool, dist: Option<f64>) -> LojaGerenciar {
        LojaGerenciar {
            loja: LojaDb {
                market_id: id.into(),
                nome: id.into(),
                ativa,
                ext: None,
            },
            disponivel: true,
            distancia: dist,
        }
    }

    #[test]
    fn juntar_mantem_ordem_e_marca_indisponivel() {
        let atual = vec![lg("b", true, None), lg("x", true, None)];
        let api = vec![lg("a", false, Some(1.0)), lg("b", false, Some(2.0))];
        let r = juntar(&atual, api, &["a".into(), "b".into()]);
        let ids: Vec<&str> = r.iter().map(|l| l.loja.market_id.as_str()).collect();
        assert_eq!(ids, ["b", "x", "a"]);
        assert!(r[0].loja.ativa && r[0].disponivel && r[0].distancia == Some(2.0));
        assert!(!r[1].disponivel, "x sumiu da API");
        assert!(!r[2].loja.ativa);
    }

    #[test]
    fn grupos_e_faixa() {
        assert!(grupo_aceito("food service") && grupo_aceito("Mercado"));
        assert!(!grupo_aceito("Farmácia"));
        assert_eq!(faixa(&[350, 350]), "R$ 3,50");
        assert_eq!(faixa(&[350, 499]), "R$ 3,50 a 4,99");
        assert_eq!(faixa(&[]), "sem estoque");
    }
}
