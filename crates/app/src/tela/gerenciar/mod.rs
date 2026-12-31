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
use nucleo::valores::{contar, normalizar, reais};

use super::formulario::{
    AVISO_PADRAO, INTERVALO_PADRAO, REPETIR_MIN, REPETIR_VEZES, Tempo, UnidadeTempo, ler_medida,
    ler_preco, nome_limpo, texto_intervalo, texto_medida, texto_preco, validar_intervalo,
};
use super::tema::{Paleta, Tema, VERDE, VERMELHO, negrito};
use super::{Aba, App, Msg};

/// Chaves dos ajustes na tabela meta.
pub const META_TEMA: &str = "tema";
pub const META_CEP: &str = "cep";
pub use crate::agenda::{
    META_AVISO, META_INTERVALO, META_REPETIR, META_REPETIR_MIN, META_REPETIR_VEZES,
};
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
    pub repetir: bool,
    pub repetir_min: i64,
    pub repetir_vezes: i64,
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
    /// Lista completa de lojas do site.
    Catalogo(Result<Vec<mateus::lojas::LojaCatalogo>, String>),
    Feito(Result<String, String>),
    /// Resultado da procura (true = pedida pela pessoa, mostra "ja esta na ultima").
    Atualizacao(Result<Option<Novidade>, String>, bool),
    /// Download/troca terminou: Ok = sair para a versao nova abrir.
    Aplicada(Result<(), String>),
    /// Copia do som escolhido (origem, onde ficou).
    SomCopiado(std::path::PathBuf, Result<std::path::PathBuf, String>),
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
    /// "/kg" quando o alvo e por medida; vazio = preco da embalagem.
    unidade_alvo: String,
    erro: Option<String>,
}

/// Estado da janela com a lista completa de lojas.
#[derive(Default)]
struct Catalogo {
    lojas: Option<Vec<mateus::lojas::LojaCatalogo>>,
    carregando: bool,
    erro: Option<String>,
    uf: String,
    cidade: String,
    filtro: String,
    mostrar_todas: bool,
    marcadas: std::collections::HashSet<String>,
}

struct Remocao {
    barcode: String,
    nome: String,
    apagar: bool,
}

/// Som escolhido no disco, esperando o nome.
pub(in crate::tela) struct SomNovo {
    origem: std::path::PathBuf,
    nome: String,
    erro: Option<String>,
    copiando: bool,
}

type Tempos = (i64, i64, i64, i64);

#[derive(Default)]
pub struct Gerenciar {
    som_novo: Option<SomNovo>,
    /// Loja a remover (id, nome), esperando a confirmacao.
    loja_remover: Option<(String, String)>,
    /// Som a remover (nome, arquivo), esperando a confirmacao.
    som_apagar: Option<(String, std::path::PathBuf)>,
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
    /// Janela "Escolher entre todas as lojas".
    catalogo: Option<Catalogo>,
    catalogo_aberto: bool,
    // avisos
    /// Avisos: por padrao so os nao lidos; true mostra tambem os lidos.
    mostrar_todos: bool,
    // ajustes
    cep_salvo: Option<String>,
    intervalo: Tempo,
    aviso: Tempo,
    repetir: bool,
    repetir_apos: Tempo,
    repetir_vezes: i64,
    erro_ajustes: Option<String>,
    pub fechar_bandeja: bool,
    /// Ajustes de tempo: ultimo valor salvo, ultimo visto e quando mudou.
    /// (intervalo, tempo entre avisos, repetir apos, vezes).
    salvo: Tempos,
    visto: Tempos,
    mudou_em: f64,
    msg_em: Option<f64>,
    pub novidade: Option<Novidade>,
    /// Janela "Atualizar para a versao x?" aberta (clique no aviso de versao nova).
    pub perguntar_atualizacao: bool,
    /// Erro da ultima tentativa de atualizar, mostrado na janela.
    pub erro_atualizacao: Option<String>,
    procurando: bool,
    atualizando: bool,
    procurar_auto: bool,
    procura_iniciada: bool,
    avisos_ligados: bool,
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
            repetir: b.meta(META_REPETIR)?.as_deref() != Some("0"),
            repetir_min: num(META_REPETIR_MIN, REPETIR_MIN)?,
            repetir_vezes: num(META_REPETIR_VEZES, REPETIR_VEZES)?,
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

/// Loja escolhida na lista completa: entra marcada para monitorar, como "nao entrega"
/// (quem entrega no CEP ja veio na busca pelo CEP) e sem distancia.
fn fora_da_regiao(l: &mateus::lojas::LojaCatalogo) -> LojaGerenciar {
    LojaGerenciar {
        loja: LojaDb {
            market_id: l.id.clone(),
            nome: nome_limpo(&l.nome),
            ativa: true,
            ext: l.ext.clone(),
        },
        disponivel: false,
        distancia: None,
    }
}

/// Acrescenta as lojas de fora que ainda nao estao na lista; as que ja estao ficam como
/// estao (inclusive "entrega" e distancia). Devolve quantas entraram.
fn juntar_fora(lista: &mut Vec<LojaGerenciar>, novas: Vec<LojaGerenciar>) -> usize {
    let mut n = 0;
    for l in novas {
        if !lista.iter().any(|x| x.loja.market_id == l.loja.market_id) {
            lista.push(l);
            n += 1;
        }
    }
    n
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

mod ajustes;
mod avisos;
mod cadastro;
mod lojas;

impl App {
    pub(super) fn carregar_ger(&mut self, ctx: &egui::Context) {
        let (tx, banco, ctx) = (self.tx.clone(), self.banco.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Ger(MsgG::Dados(ler_dados(&banco))));
            ctx.request_repaint();
        });
    }

    /// Grava no banco numa thread; ao terminar recarrega a vitrine e as abas de gerenciar.
    pub(in crate::tela) fn executar<F>(&mut self, ctx: &egui::Context, f: F)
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

    /// Devolve true se a vitrine e estas abas precisam ser lidas de novo do banco.
    pub(super) fn receber_ger(&mut self, ctx: &egui::Context, m: MsgG) -> bool {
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
                    g.repetir_apos = Tempo::de_min(d.ajustes.repetir_min);
                    g.repetir_vezes = d.ajustes.repetir_vezes;
                    g.salvo = (
                        d.ajustes.intervalo,
                        d.ajustes.aviso,
                        d.ajustes.repetir_min,
                        d.ajustes.repetir_vezes,
                    );
                    g.visto = g.salvo;
                }
                g.fechar_bandeja = d.ajustes.fechar;
                g.procurar_auto = d.ajustes.procurar;
                g.avisos_ligados = d.ajustes.avisos_ligados;
                g.repetir = d.ajustes.repetir;
                if !g.carregado {
                    // padrao: iniciar com o Windows ligado, aplicado so na primeira vez
                    if !d.ajustes.inicio_configurado && cfg!(windows) {
                        if let Err(e) = crate::sistema::definir_inicio(true) {
                            crate::registro::erro(&format!("iniciar com o Windows: {e}"));
                        }
                        let banco = self.banco.clone();
                        std::thread::spawn(move || {
                            if let Err(e) = Banco::abrir(&banco)
                                .and_then(|b| gravar_ajuste(&b, META_INICIO, "1"))
                            {
                                crate::registro::erro(&format!("gravar ajuste de início: {e}"));
                            }
                        });
                    }
                }
                if !self.ger.procura_iniciada {
                    self.ger.procura_iniciada = true;
                    // uma procura por dia; o ajuste e relido a cada vez, entao desligar
                    // (ou religar) em Ajustes vale sem reiniciar o app
                    let (tx, ctx, banco) = (self.tx.clone(), ctx.clone(), self.banco.clone());
                    std::thread::spawn(move || {
                        loop {
                            let ligado = Banco::abrir(&banco)
                                .and_then(|b| b.meta(META_PROCURAR))
                                .map(|v| v.as_deref() != Some("0"))
                                .unwrap_or(true);
                            if ligado {
                                let r = crate::atualizacao::procurar();
                                if tx.send(Msg::Ger(MsgG::Atualizacao(r, false))).is_err() {
                                    return;
                                }
                                ctx.request_repaint();
                            }
                            std::thread::sleep(std::time::Duration::from_secs(24 * 3600));
                        }
                    });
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
            MsgG::Catalogo(r) => {
                if let Some(c) = &mut g.catalogo {
                    c.carregando = false;
                    match r {
                        Ok(l) => {
                            if c.uf.is_empty() {
                                // comeca no estado com mais lojas
                                let mut n: std::collections::HashMap<&str, usize> =
                                    std::collections::HashMap::new();
                                for x in &l {
                                    *n.entry(x.uf.as_str()).or_default() += 1;
                                }
                                c.uf = n
                                    .into_iter()
                                    .max_by_key(|(_, k)| *k)
                                    .map(|(u, _)| u.to_string())
                                    .unwrap_or_default();
                            }
                            c.lojas = Some(l);
                        }
                        Err(e) => c.erro = Some(e),
                    }
                }
            }
            MsgG::Atualizacao(r, pedida) => {
                g.procurando = false;
                match r {
                    Ok(Some(n)) => {
                        // avisa no Windows uma vez por versao nova
                        let avisar = g.novidade.as_ref().map(|a| &a.versao) != Some(&n.versao);
                        if avisar && !pedida {
                            let r = crate::sistema::notificar(
                                "Atualização disponível",
                                &format!(
                                    "Monitor de Preços {} — abra a tela Sobre para atualizar",
                                    n.versao
                                ),
                                None,
                                |_| {},
                            );
                            if let Err(e) = r {
                                crate::registro::erro(&format!("notificação do Windows: {e}"));
                            }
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
                    Err(e) => {
                        g.erro_atualizacao = Some(e.clone());
                        g.msg = Some(Err(format!("atualização falhou: {e}")));
                    }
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
                self.acordar_agenda();
                return true;
            }
            MsgG::SomCopiado(origem, r) => {
                // a janela pode ter sido fechada (ou trocada de som) no meio da copia
                let aberta = g.som_novo.as_mut().filter(|s| s.origem == origem);
                match (r, aberta) {
                    (Ok(destino), aberta) => {
                        if aberta.is_some() {
                            g.som_novo = None;
                            self.gravar_som(ctx, crate::som::Som::Arquivo(destino));
                        }
                        self.disco.reler();
                    }
                    (Err(e), Some(s)) => {
                        s.copiando = false;
                        s.erro = Some(e);
                    }
                    (Err(e), None) => crate::registro::erro(&format!("copiar som: {e}")),
                }
            }
        }
        false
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
                                    ui.label(
                                        RichText::new(&texto)
                                            .color(super::tema::paleta(ui.ctx()).vermelho),
                                    );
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
    fn lojas_de_fora_entram_sem_repetir() {
        let cat = |id: &str| mateus::lojas::LojaCatalogo {
            id: id.into(),
            nome: format!("Loja {id}"),
            ext: Some("9".into()),
            endereco: String::new(),
            uf: "MA".into(),
            cidade: "C".into(),
        };
        let mut lista = vec![lg("a", true, Some(1.0))];
        let novas = vec![fora_da_regiao(&cat("a")), fora_da_regiao(&cat("z"))];
        assert_eq!(juntar_fora(&mut lista, novas), 1);
        assert_eq!(lista.len(), 2);
        assert!(
            lista[0].disponivel && lista[0].distancia == Some(1.0),
            "a nao muda"
        );
        let z = &lista[1];
        assert!(!z.disponivel && z.distancia.is_none() && z.loja.ativa);
        assert_eq!(z.loja.ext.as_deref(), Some("9"));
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
