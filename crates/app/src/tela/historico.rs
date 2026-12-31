//! Historico de um produto e comparacao de varios no mesmo grafico.

use dados::{Cartao, PontoSerie, PrecosLojas};
use eframe::egui::{self, Color32, RichText};
use egui_plot::{FilledArea, HLine, Line, LineStyle, Plot, PlotPoints, Points, Text};
use nucleo::valores::{Escala, Unidade, data_hora, reais};

use super::modelo::{
    Dia, agora_dias, data_curta, dias, escala, falta, por_dia, por_escala, unidade,
};
use super::tema::{AZUL, LARANJA, Paleta, negrito};

pub const PERIODOS: [(i64, &str); 5] = [
    (7, "7 dias"),
    (30, "30 dias"),
    (90, "90 dias"),
    (180, "180 dias"),
    (365, "1 ano"),
];

/// Cores das linhas da comparacao; a primeira e a segunda mudam com o tema.
pub const CORES: [Color32; 8] = [
    AZUL,
    Color32::from_rgb(0xC2, 0x41, 0x0C),
    Color32::from_rgb(0x00, 0x96, 0x88),
    Color32::from_rgb(0xD9, 0x2D, 0x6B),
    Color32::from_rgb(0x8E, 0x44, 0xAD),
    Color32::from_rgb(0x5D, 0x8C, 0x00),
    Color32::from_rgb(0xB4, 0x7A, 0x09),
    Color32::from_rgb(0x64, 0x74, 0x8B),
];

pub fn cor_da_linha(i: usize, p: &Paleta) -> Color32 {
    match i % CORES.len() {
        0 => p.preco,
        // laranja da campanha: mais claro, le bem sobre o fundo escuro e o branco
        1 if p.preco != AZUL => LARANJA,
        i => CORES[i],
    }
}

/// Preco na escala escolhida (None = preco da embalagem), em centavos.
pub fn na_escala(c: &Cartao, centavos: i64, esc: Option<Escala>) -> Option<i64> {
    match esc {
        Some(e) => por_escala(c, centavos, e),
        None => Some(centavos),
    }
}

/// O mesmo, em reais, para desenhar.
fn valor(c: &Cartao, centavos: i64, esc: Option<Escala>) -> Option<f64> {
    na_escala(c, centavos, esc).map(|v| v as f64 / 100.0)
}

/// Trechos do grafico em degraus: (inicio, fim, tracejado). So horizontais e verticais;
/// tracejado quando passaram mais de 24 h sem checagem; sem estoque vira lacuna.
pub fn degraus(pts: &[(f64, Option<f64>)], agora: f64) -> Vec<([f64; 2], [f64; 2], bool)> {
    let mut segs = Vec::new();
    let mut ant: Option<(f64, f64)> = None;
    for &(x, v) in pts {
        if let Some((xa, va)) = ant {
            let longe = x - xa > 1.0;
            segs.push(([xa, va], [x, va], longe));
            if let Some(v) = v
                && (v - va).abs() > 1e-9
            {
                segs.push(([x, va], [x, v], longe));
            }
        }
        ant = v.map(|v| (x, v));
    }
    if let Some((xa, va)) = ant
        && agora > xa + 1e-4
    {
        segs.push(([xa, va], [agora, va], agora - xa > 1.0));
    }
    segs.retain(|(a, b, _)| (a[0] - b[0]).abs() > 1e-9 || (a[1] - b[1]).abs() > 1e-9);
    segs
}

/// Trechos seguidos com preco, em degraus, para pintar a area sob a linha.
fn areas(pts: &[(f64, Option<f64>)], agora: f64) -> Vec<(Vec<f64>, Vec<f64>)> {
    let mut saida: Vec<(Vec<f64>, Vec<f64>)> = Vec::new();
    let mut atual: (Vec<f64>, Vec<f64>) = Default::default();
    let mut ant: Option<f64> = None;
    for &(x, v) in pts {
        if let Some(va) = ant {
            atual.0.push(x);
            atual.1.push(va);
        }
        match v {
            Some(v) => {
                if ant != Some(v) {
                    atual.0.push(x);
                    atual.1.push(v);
                }
            }
            None if !atual.0.is_empty() => saida.push(std::mem::take(&mut atual)),
            None => {}
        }
        ant = v;
    }
    if let Some(va) = ant {
        atual
            .0
            .push(agora.max(atual.0.last().copied().unwrap_or(agora)));
        atual.1.push(va);
        saida.push(atual);
    }
    saida.retain(|a| a.0.len() > 1);
    saida
}

/// Cada trecho e uma linha de 2 pontos: sem juncoes entre trechos, o desenho nunca
/// "preenche" o canto do degrau.
fn linhas(
    nome: &str,
    c: &Cartao,
    serie: &[PontoSerie],
    esc: Option<Escala>,
    cor: Color32,
    agora: f64,
) -> Vec<Line<'static>> {
    let pts: Vec<(f64, Option<f64>)> = serie
        .iter()
        .filter_map(|p| dias(&p.quando).map(|x| (x, p.menor.and_then(|m| valor(c, m, esc)))))
        .collect();
    let segs = degraus(&pts, agora);
    let primeiro = segs.iter().position(|s| !s.2).unwrap_or(0);
    segs.into_iter()
        .enumerate()
        .map(|(i, (a, b, tracejado))| {
            let l = Line::new(
                if i == primeiro {
                    nome.to_string()
                } else {
                    String::new()
                },
                PlotPoints::new(vec![a, b]),
            )
            .color(cor);
            if tracejado {
                l.width(1.5).style(LineStyle::dashed_loose())
            } else {
                l.width(2.0)
            }
        })
        .collect()
}

fn eixo_data(x: f64) -> String {
    let segundos = (x * 86_400.0) as i64;
    chrono::DateTime::from_timestamp(segundos, 0)
        .map(|t| t.format("%d/%m").to_string())
        .unwrap_or_default()
}

/// Ponto marcado num grafico, guardado na janela. Vale enquanto o produto dele e o periodo
/// estiverem na tela.
#[derive(Debug, Clone, PartialEq)]
pub struct Marca {
    pub periodo: i64,
    pub barcode: String,
    pub checagem: i64,
}

/// Uma checagem que pode ser mostrada pelo clique ou pelo mouse.
#[derive(Debug, Clone, PartialEq)]
pub struct Alvo<'a> {
    pub barcode: &'a str,
    pub checagem: i64,
    pub x: f64,
    /// None = sem preco nessa checagem (sem estoque ou sem o produto).
    pub y: Option<f64>,
    pub texto: String,
    pub cor: Color32,
}

/// O que um clique (ou o mouse) no grafico aponta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Apontado {
    /// Bem em cima de um ponto.
    Ponto(usize),
    /// Entre checagens: a anterior no tempo, da linha mais proxima.
    Anterior(usize),
    /// Antes da primeira checagem ou depois da ultima.
    Fora,
}

/// Distancia (pixels) para o clique contar como em cima do ponto.
const RAIO: f32 = 14.0;

/// Escolhe a checagem apontada. `alvos` vem por produto, cada um em ordem de tempo; `tela`
/// leva (dia, preco) para pixels; `base` e a altura onde ficam os pontos sem preco.
pub fn apontar(
    alvos: &[Alvo<'_>],
    pos: egui::Pos2,
    tela: impl Fn(f64, f64) -> egui::Pos2,
    base: f32,
) -> Apontado {
    let em = |a: &Alvo<'_>| match a.y {
        Some(y) => tela(a.x, y),
        None => egui::pos2(tela(a.x, 0.0).x, base),
    };
    let perto = alvos
        .iter()
        .enumerate()
        .map(|(i, a)| (i, em(a).distance(pos)))
        .filter(|(_, d)| *d <= RAIO)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((i, _)) = perto {
        return Apontado::Ponto(i);
    }
    let ultimo = alvos.iter().map(|a| em(a).x).fold(f32::MIN, f32::max);
    if pos.x > ultimo {
        return Apontado::Fora;
    }
    // a anterior de cada produto; entre elas, a da linha mais proxima na vertical
    let mut melhor: Option<(usize, f32)> = None;
    let mut inicio = 0;
    for grupo in alvos.chunk_by(|a, b| a.barcode == b.barcode) {
        let n = grupo.partition_point(|a| em(a).x <= pos.x);
        if n > 0 {
            let d = (em(&grupo[n - 1]).y - pos.y).abs();
            if melhor.is_none_or(|(_, m)| d < m) {
                melhor = Some((inicio + n - 1, d));
            }
        }
        inicio += grupo.len();
    }
    melhor.map_or(Apontado::Fora, |(i, _)| Apontado::Anterior(i))
}

/// Checagens de um produto como alvos do mouse. `nome`: Comparar diz de qual produto e.
fn alvos_de<'a>(
    c: &'a Cartao,
    serie: &[PontoSerie],
    esc: Option<Escala>,
    nome: bool,
    cor: Color32,
) -> Vec<Alvo<'a>> {
    let un = sufixo(c, esc);
    serie
        .iter()
        .filter_map(|s| {
            let y = match s.menor {
                Some(m) => Some(valor(c, m, esc)?),
                None => None,
            };
            let preco = match y {
                Some(v) => format!("R$ {}{un}", reais((v * 100.0).round() as i64)),
                None => super::maiuscula(falta(s.sem_produto)),
            };
            let quando = data_hora(&s.quando);
            Some(Alvo {
                barcode: &c.barcode,
                checagem: s.checagem,
                x: dias(&s.quando)?,
                y,
                texto: if nome {
                    format!("{} · {preco} · {quando}", c.nome)
                } else {
                    format!("{preco} · {quando}")
                },
                cor,
            })
        })
        .collect()
}

/// "/L", "/100 g"... quando o preco mostrado e por medida; vazio = preco da embalagem.
fn sufixo(c: &Cartao, esc: Option<Escala>) -> String {
    match esc {
        Some(e) => format!("/{}", e.sigla()),
        // granel: o preco ja e por kg ou L
        None if c.granel => unidade(c).map_or(String::new(), |u| format!("/{}", u.sigla())),
        None => String::new(),
    }
}

/// Alvo marcado, se ele ainda esta no grafico. Sem ele (outro produto ou periodo), desmarca.
fn conferir_marca(marca: &mut Option<Marca>, alvos: &[Alvo<'_>], periodo: i64) -> Option<usize> {
    let m = marca.as_ref()?;
    let i = alvos
        .iter()
        .position(|a| a.checagem == m.checagem && a.barcode == m.barcode)
        .filter(|_| m.periodo == periodo);
    // a serie ainda esta sendo lida: espera
    if i.is_none() && (m.periodo != periodo || !alvos.is_empty()) {
        *marca = None;
    }
    i
}

/// Linha acima do grafico: o ponto marcado, com o botao para voltar, ou a ultima checagem.
fn linha_marcado(
    ui: &mut egui::Ui,
    marca: &mut Option<Marca>,
    atual: Option<usize>,
    alvos: &[Alvo<'_>],
    p: &Paleta,
) {
    ui.horizontal_wrapped(|ui| {
        // a mesma altura com e sem o botao: o grafico nao pula
        ui.set_min_height(30.0);
        let texto = |ui: &mut egui::Ui, t: &str| {
            ui.label(RichText::new(t).font(negrito(14.0)).color(p.texto));
        };
        if let Some(a) = atual.and_then(|i| alvos.get(i)) {
            texto(ui, &a.texto);
            let esc = ui.ctx().memory(|m| m.focused().is_none())
                && !egui::Popup::is_any_open(ui.ctx())
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
            if ui
                .button("× Voltar à última checagem")
                .on_hover_text("ou tecle Esc")
                .clicked()
                || esc
            {
                *marca = None;
            }
            return;
        }
        if let Some(a) = alvos.iter().max_by(|a, b| a.x.total_cmp(&b.x)) {
            texto(ui, &format!("Última checagem: {}", a.texto));
        }
        ui.label(RichText::new("Clique no gráfico para ver outra data").color(p.fraco));
    });
}

/// Bolinha do ponto marcado, na cor da linha dele; sem preco, fica na base do grafico.
fn desenhar_marcado(pl: &mut egui_plot::PlotUi<'_>, a: Option<&Alvo<'_>>, borda: Color32) {
    let Some(a) = a else {
        return;
    };
    let y = a.y.unwrap_or_else(|| pl.plot_bounds().min()[1]);
    for (raio, cor) in [(8.0, borda), (5.5, a.cor)] {
        pl.points(
            Points::new(String::new(), vec![[a.x, y]])
                .radius(raio)
                .color(cor)
                .allow_hover(false),
        );
    }
}

/// Depois do grafico: a dica do mouse e o clique, os dois com a mesma regra. Clicar de novo
/// no ponto marcado, antes da primeira checagem ou depois da ultima desmarca.
fn tratar_mouse(
    r: egui_plot::PlotResponse<()>,
    marca: &mut Option<Marca>,
    alvos: &[Alvo<'_>],
    periodo: i64,
) {
    let t = r.transform;
    let base = r.response.rect.bottom();
    let em = |pos| {
        apontar(
            alvos,
            pos,
            |x, y| t.position_from_point(&egui_plot::PlotPoint::new(x, y)),
            base,
        )
    };
    if r.response.clicked()
        && let Some(pos) = r.response.interact_pointer_pos()
    {
        let nova = |a: &Alvo<'_>| Marca {
            periodo,
            barcode: a.barcode.to_string(),
            checagem: a.checagem,
        };
        *marca = match em(pos) {
            Apontado::Ponto(i) => Some(nova(&alvos[i])).filter(|n| marca.as_ref() != Some(n)),
            Apontado::Anterior(i) => Some(nova(&alvos[i])),
            Apontado::Fora => None,
        };
        // um produto so: a ultima checagem ja e o que aparece sem nada marcado
        let ultima = alvos.last().filter(|u| u.barcode == alvos[0].barcode);
        if marca.as_ref().map(|m| m.checagem) == ultima.map(|u| u.checagem) {
            *marca = None;
        }
        r.response.ctx.request_repaint();
    }
    if let Some(pos) = r.response.hover_pos()
        && let Apontado::Ponto(i) | Apontado::Anterior(i) = em(pos)
    {
        r.response.on_hover_text_at_pointer(&alvos[i].texto);
    }
}

/// Grade quase invisivel.
fn cor_grade(ui: &egui::Ui) -> Color32 {
    ui.visuals().text_color().gamma_multiply(0.12)
}

pub fn grafico_produto(
    ui: &mut egui::Ui,
    c: &Cartao,
    serie: &[PontoSerie],
    esc: Option<Escala>,
    (marca, periodo): (&mut Option<Marca>, i64),
    p: &Paleta,
) -> Option<i64> {
    let agora = agora_dias();
    let pontos: Vec<(f64, f64, &PontoSerie)> = serie
        .iter()
        .filter_map(|s| {
            let x = dias(&s.quando)?;
            let v = valor(c, s.menor?, esc)?;
            Some((x, v, s))
        })
        .collect();
    let menor = pontos.iter().min_by(|a, b| a.1.total_cmp(&b.1));
    let maior = pontos.iter().max_by(|a, b| a.1.total_cmp(&b.1));
    let x0 = pontos.iter().map(|p| p.0).fold(f64::MAX, f64::min);
    let x1 = pontos
        .iter()
        .map(|p| p.0)
        .fold(f64::MIN, f64::max)
        .max(agora);
    // preco sempre igual: so um marcador
    let maior = maior.filter(|m| menor.is_none_or(|n| (m.1 - n.1).abs() > 1e-9));
    let alvo = c.alvo.and_then(|a| valor(c, a, esc));
    let cor_texto = p.texto;
    let alvos = alvos_de(c, serie, esc, false, p.preco);
    let atual = conferir_marca(marca, &alvos, periodo);
    let grade = cor_grade(ui);
    // folga em cima e embaixo para os textos de menor e maior nao tocarem a borda
    let valores = || pontos.iter().map(|q| q.1).chain(alvo);
    let (lo, hi) = (
        valores().fold(f64::MAX, f64::min),
        valores().fold(f64::MIN, f64::max),
    );
    let folga = ((hi - lo) * 0.16).max(0.05);
    let limites = (lo <= hi).then_some((lo - folga, hi + folga));
    let serie_xy: Vec<(f64, Option<f64>)> = serie
        .iter()
        .filter_map(|s| dias(&s.quando).map(|x| (x, s.menor.and_then(|m| valor(c, m, esc)))))
        .collect();
    linha_marcado(ui, marca, atual, &alvos, p);
    let marcado = atual.filter(|_| marca.is_some()).and_then(|i| alvos.get(i));
    let r = Plot::new(("historico", c.barcode.clone()))
        .grid_color(grade)
        .show_background(false)
        .set_margin_fraction(egui::vec2(0.01, 0.0))
        .height(270.0)
        .x_axis_formatter(|m, _| eixo_data(m.value))
        .y_axis_formatter(move |m, _| format!("{:.2}", m.value).replace('.', ","))
        // a dica do mouse e feita depois, com a mesma regra do clique
        .label_formatter(|_| None)
        .allow_scroll(false)
        .show(ui, |pl| {
            if let Some((base, topo)) = limites {
                pl.add(
                    Points::new(String::new(), vec![[x1, base], [x1, topo]])
                        .radius(0.0)
                        .color(Color32::TRANSPARENT)
                        .allow_hover(false),
                );
                for (xs, ys) in areas(&serie_xy, agora) {
                    let chao = vec![base; xs.len()];
                    pl.add(
                        FilledArea::new(String::new(), &xs, &chao, &ys)
                            .fill_color(p.preco.gamma_multiply(0.12))
                            .allow_hover(false),
                    );
                }
            }
            for l in linhas(&c.nome, c, serie, esc, p.preco, agora) {
                pl.line(l);
            }
            if let Some(a) = alvo {
                pl.hline(
                    HLine::new("alvo", a)
                        .color(p.verde)
                        .style(LineStyle::dashed_dense()),
                );
            }
            let marcado_x = marcado.map(|a| a.x);
            for (ponto, cor, txt) in [(menor, p.verde, "menor"), (maior, p.vermelho, "maior")] {
                if let Some((x, v, s)) = ponto {
                    if marcado_x == Some(*x) {
                        continue;
                    }
                    pl.points(
                        Points::new(String::new(), vec![[*x, *v]])
                            .radius(4.0)
                            .color(cor),
                    );
                    pl.text(
                        Text::new(
                            String::new(),
                            [*x, *v].into(),
                            RichText::new(format!(
                                "{txt} R$ {} ({})",
                                reais((*v * 100.0).round() as i64),
                                data_curta(&s.quando)
                            ))
                            .color(cor_texto)
                            .size(13.0),
                        )
                        // perto da borda direita o rotulo vai para a esquerda do ponto
                        // o menor escreve embaixo do ponto e o maior em cima, fora da linha
                        .anchor(
                            match (*x > x0 + 0.75 * (x1 - x0), txt == "menor") {
                                (true, true) => egui::Align2::RIGHT_TOP,
                                (false, true) => egui::Align2::LEFT_TOP,
                                (true, false) => egui::Align2::RIGHT_BOTTOM,
                                (false, false) => egui::Align2::LEFT_BOTTOM,
                            },
                        ),
                    );
                }
            }
            desenhar_marcado(pl, marcado, cor_texto);
        });
    tratar_mouse(r, marca, &alvos, periodo);
    marcado.map(|a| a.checagem)
}

/// Espaco entre colunas das tabelas abaixo do grafico.
const ESPACO_COL: f32 = 24.0;

/// Larguras das colunas para a tabela ocupar `largura` (menos a folga da barra).
/// `primeira_larga`: a primeira coluna (nome) fica com o que sobra; senao, todas iguais.
pub fn larguras_colunas(largura: f32, n: usize, primeira_larga: bool) -> Vec<f32> {
    if n == 0 {
        return Vec::new();
    }
    let util = (largura - super::FOLGA_BARRA - ESPACO_COL * (n as f32 - 1.0)).max(n as f32 * 60.0);
    if primeira_larga && n > 1 {
        // o nome da loja tem preferencia: as colunas de numeros encolhem ate 72
        let outra = ((util - 270.0) / (n as f32 - 1.0)).clamp(72.0, 110.0);
        let primeira = (util - outra * (n as f32 - 1.0)).max(160.0);
        std::iter::once(primeira)
            .chain(std::iter::repeat_n(outra, n - 1))
            .collect()
    } else {
        vec![util / n as f32; n]
    }
}

/// Cabecalho de coluna que fixa a largura dela.
fn cabecalho(ui: &mut egui::Ui, t: &str, largura: f32, p: &Paleta) {
    ui.allocate_ui_with_layout(
        egui::vec2(largura, 18.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_width(largura);
            ui.label(RichText::new(t).font(negrito(12.0)).color(p.fraco));
        },
    );
}

/// Precos de todas as lojas que tinham o produto numa checagem, como no feed antigo:
/// menor preco em negrito, seta comparando com a checagem anterior da mesma loja.
pub fn tabela_lojas(ui: &mut egui::Ui, c: &Cartao, pl: &PrecosLojas, p: &Paleta) {
    quadro_tabela(ui, p, "tabela_lojas", |ui| conteudo_lojas(ui, c, pl, p));
}

fn conteudo_lojas(ui: &mut egui::Ui, c: &Cartao, pl: &PrecosLojas, p: &Paleta) {
    ui.label(
        RichText::new(format!("Lojas em {}", data_hora(&pl.quando)))
            .font(negrito(14.0))
            .color(p.texto),
    );
    if pl.linhas.is_empty() {
        ui.label(RichText::new("Nenhuma loja com o produto à venda nesta checagem").color(p.fraco));
        return;
    }
    let esc = escala(c).filter(|_| unidade(c) != Some(Unidade::Un));
    // o menor e na base de comparacao: no granel, o menor por kg, nao a menor porcao
    let menor = pl.linhas.iter().map(|l| l.por_cmp).min();
    let mut cab = vec!["Loja".to_string(), "De".into(), "Por".into()];
    if let Some(e) = esc {
        cab.push(format!("R$/{}", e.sigla()));
    }
    cab.push("Estoque".into());
    let larguras = larguras_colunas(ui.available_width(), cab.len(), true);
    egui::Grid::new(("grade_lojas", c.barcode.clone()))
        .striped(true)
        .num_columns(cab.len())
        .spacing([ESPACO_COL, 6.0])
        .show(ui, |ui| {
            for (t, w) in cab.iter().zip(&larguras) {
                cabecalho(ui, t, *w, p);
            }
            ui.end_row();
            for l in &pl.linhas {
                let destaque = Some(l.por_cmp) == menor;
                let forte = |t: String| {
                    if destaque {
                        RichText::new(t).font(negrito(14.0)).color(p.texto)
                    } else {
                        RichText::new(t).color(p.texto)
                    }
                };
                ui.add(egui::Label::new(forte(l.nome.clone())).truncate());
                match l.de.filter(|d| *d > l.por) {
                    Some(d) => ui.label(RichText::new(reais(d)).strikethrough().color(p.fraco)),
                    None => ui.label(""),
                };
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(forte(reais(l.por)));
                    match l.anterior {
                        Some(a) if l.por < a => {
                            ui.label(RichText::new("▼").color(p.verde))
                                .on_hover_text(format!("antes R$ {}", reais(a)));
                        }
                        Some(a) if l.por > a => {
                            ui.label(RichText::new("▲").color(p.vermelho))
                                .on_hover_text(format!("antes R$ {}", reais(a)));
                        }
                        _ => {}
                    }
                });
                if let Some(e) = esc {
                    let v = if pl.por_unidade {
                        Some(e.da_base(l.por_cmp))
                    } else {
                        por_escala(c, l.por, e)
                    };
                    ui.label(forte(v.map(reais).unwrap_or_default()));
                }
                ui.label(
                    l.estoque
                        .map(|e| format!("{e}").replace('.', ","))
                        .unwrap_or_else(|| "-".into()),
                );
                ui.end_row();
            }
        });
}

/// `esc` e a escala comum aos produtos da comparacao.
pub fn grafico_comparar(
    ui: &mut egui::Ui,
    itens: &[(&Cartao, &[PontoSerie])],
    esc: Option<Escala>,
    (marca, periodo): (&mut Option<Marca>, i64),
    p: &Paleta,
) {
    let agora = agora_dias();
    let alvos: Vec<Alvo<'_>> = itens
        .iter()
        .enumerate()
        .flat_map(|(i, (c, s))| alvos_de(c, s, esc, true, cor_da_linha(i, p)))
        .collect();
    let atual = conferir_marca(marca, &alvos, periodo);
    let cor_texto = p.texto;
    let grade = cor_grade(ui);
    linha_marcado(ui, marca, atual, &alvos, p);
    let marcado = atual.filter(|_| marca.is_some()).and_then(|i| alvos.get(i));
    let r = Plot::new("comparar")
        .grid_color(grade)
        .show_background(false)
        .height(320.0)
        .x_axis_formatter(|m, _| eixo_data(m.value))
        .y_axis_formatter(|m, _| format!("{:.2}", m.value).replace('.', ","))
        .label_formatter(|_| None)
        .allow_scroll(false)
        .show(ui, |pl| {
            for (i, (c, s)) in itens.iter().enumerate() {
                for l in linhas(&c.nome, c, s, esc, cor_da_linha(i, p), agora) {
                    pl.line(l);
                }
            }
            desenhar_marcado(pl, marcado, cor_texto);
        });
    tratar_mouse(r, marca, &alvos, periodo);
}

/// Quadro branco em volta das tabelas do historico.
fn quadro_tabela(ui: &mut egui::Ui, p: &Paleta, id: &str, f: impl FnOnce(&mut egui::Ui)) {
    super::pecas::quadro(p)
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // janela muito estreita: a tabela rola de lado dentro do quadro
            egui::ScrollArea::horizontal().id_salt(id).show(ui, f);
        });
}

/// Resumo por dia, na mesma escala do grafico (None = preco da embalagem).
pub fn tabela(
    ui: &mut egui::Ui,
    c: &Cartao,
    serie: &[PontoSerie],
    esc: Option<Escala>,
    p: &Paleta,
) {
    quadro_tabela(ui, p, "tabela_dias", |ui| {
        ui.label(
            RichText::new(match sufixo(c, esc) {
                s if s.is_empty() => "Dia a dia".to_string(),
                s => format!("Dia a dia, em R${s}"),
            })
            .font(negrito(14.0))
            .color(p.texto),
        );
        conteudo_dias(ui, c, serie, esc, p)
    });
}

fn conteudo_dias(
    ui: &mut egui::Ui,
    c: &Cartao,
    serie: &[PontoSerie],
    esc: Option<Escala>,
    p: &Paleta,
) {
    let dias_: Vec<Dia> = por_dia(serie);
    let r = |d: &Dia, v: Option<i64>| match v {
        Some(v) => na_escala(c, v, esc).map_or("—".into(), |v| format!("R$ {}", reais(v))),
        None if d.sem_produto => "sem o produto".into(),
        None => "sem estoque".into(),
    };
    let larguras = larguras_colunas(ui.available_width(), 5, false);
    egui::Grid::new(("grade", c.barcode.clone()))
        .striped(true)
        .num_columns(5)
        .spacing([ESPACO_COL, 6.0])
        .show(ui, |ui| {
            let cab = ["Dia", "Menor", "Maior", "Último", "Checagens"];
            for (t, w) in cab.iter().zip(&larguras) {
                cabecalho(ui, t, *w, p);
            }
            ui.end_row();
            for d in dias_.iter().rev() {
                ui.label(format!(
                    "{}/{}/{}",
                    d.dia.get(8..10).unwrap_or(""),
                    d.dia.get(5..7).unwrap_or(""),
                    d.dia.get(..4).unwrap_or("")
                ));
                ui.label(r(d, d.menor));
                ui.label(r(d, d.maior));
                ui.label(r(d, d.ultimo));
                ui.label(d.checagens.to_string());
                ui.end_row();
            }
        });
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn colunas_ocupam_a_largura() {
        let soma = |v: &[f32]| v.iter().sum::<f32>() + ESPACO_COL * (v.len() as f32 - 1.0);
        let l = larguras_colunas(1000.0, 5, false);
        assert!((soma(&l) - (1000.0 - crate::tela::FOLGA_BARRA)).abs() < 0.5);
        let l = larguras_colunas(1000.0, 4, true);
        assert!(l[0] > l[1]);
        assert!((soma(&l) - (1000.0 - crate::tela::FOLGA_BARRA)).abs() < 0.5);
        assert_eq!(
            larguras_colunas(100.0, 4, true)[0],
            160.0,
            "estreita: minimo do nome"
        );
    }

    fn alvo(barcode: &str, checagem: i64, x: f64, y: Option<f64>) -> Alvo<'_> {
        Alvo {
            barcode,
            checagem,
            x,
            y,
            texto: String::new(),
            cor: AZUL,
        }
    }

    /// 1 dia = 100 px; R$ 1 = 10 px, para cima.
    fn em_pixels(x: f64, y: f64) -> egui::Pos2 {
        egui::pos2(x as f32 * 100.0, 200.0 - y as f32 * 10.0)
    }

    #[test]
    fn clique_longe_mostra_a_checagem_anterior() {
        let v = [
            alvo("a", 1, 0.0, Some(5.0)),
            alvo("a", 2, 3.0, Some(6.0)),
            alvo("a", 3, 6.0, Some(6.0)),
        ];
        let em = |x: f32, y: f32| apontar(&v, egui::pos2(x, y), em_pixels, 200.0);
        assert_eq!(em(305.0, 143.0), Apontado::Ponto(1));
        // em cima do ponto seguinte vale ele, mesmo um pouco antes
        assert_eq!(em(295.0, 140.0), Apontado::Ponto(1));
        // longe: a anterior no tempo, nunca a seguinte, em qualquer altura
        assert_eq!(em(280.0, 140.0), Apontado::Anterior(0));
        assert_eq!(em(590.0, 20.0), Apontado::Anterior(1));
        assert_eq!(em(-40.0, 150.0), Apontado::Fora);
        assert_eq!(em(640.0, 140.0), Apontado::Fora);
        assert_eq!(
            apontar(&[], egui::pos2(0.0, 0.0), em_pixels, 200.0),
            Apontado::Fora
        );
    }

    #[test]
    fn comparar_usa_a_linha_mais_proxima() {
        let v = [
            alvo("a", 1, 0.0, Some(5.0)),
            alvo("a", 2, 4.0, Some(5.0)),
            alvo("b", 1, 1.0, Some(15.0)),
            alvo("b", 2, 4.0, Some(15.0)),
        ];
        let em = |x: f32, y: f32| apontar(&v, egui::pos2(x, y), em_pixels, 200.0);
        assert_eq!(em(200.0, 140.0), Apontado::Anterior(0));
        assert_eq!(em(200.0, 60.0), Apontado::Anterior(2));
        // antes da primeira checagem de b, so existe a linha de a
        assert_eq!(em(50.0, 50.0), Apontado::Anterior(0));
    }

    #[test]
    fn checagem_sem_preco_tambem_e_apontada() {
        let v = [
            alvo("a", 1, 0.0, Some(5.0)),
            alvo("a", 2, 2.0, None),
            alvo("a", 3, 5.0, Some(5.0)),
        ];
        let em = |x: f32, y: f32| apontar(&v, egui::pos2(x, y), em_pixels, 200.0);
        assert_eq!(em(350.0, 150.0), Apontado::Anterior(1));
        assert_eq!(em(203.0, 195.0), Apontado::Ponto(1));
    }

    #[test]
    fn marca_cai_com_outro_produto_ou_periodo() {
        let v = [alvo("a", 1, 0.0, Some(5.0))];
        let nova = |barcode: &str| {
            Some(Marca {
                periodo: 30,
                barcode: barcode.into(),
                checagem: 1,
            })
        };
        let mut m = nova("a");
        assert_eq!(conferir_marca(&mut m, &v, 30), Some(0));
        assert_eq!(conferir_marca(&mut m, &[], 30), None);
        assert!(m.is_some(), "lendo a serie: espera");
        assert_eq!(conferir_marca(&mut m, &v, 7), None);
        assert!(m.is_none());
        let mut m = nova("b");
        assert_eq!(conferir_marca(&mut m, &v, 30), None);
        assert!(m.is_none());
    }

    #[test]
    fn area_para_onde_falta_preco() {
        let pts = [
            (0.0, Some(2.0)),
            (1.0, Some(3.0)),
            (2.0, None),
            (3.0, Some(1.0)),
        ];
        let a = areas(&pts, 4.0);
        assert_eq!(a.len(), 2, "sem estoque separa as areas");
        assert_eq!(a[0].0, [0.0, 1.0, 1.0, 2.0]);
        assert_eq!(a[0].1, [2.0, 2.0, 3.0, 3.0]);
        assert_eq!(a[1], (vec![3.0, 4.0], vec![1.0, 1.0]));
    }

    #[test]
    fn degraus_em_90_graus_e_tracejado_so_com_24h() {
        // 3 checagens: 2,39 -> 2,39 (6 h depois) -> 1,79 (2 dias depois); agora = +1 h
        let pts = [(0.0, Some(2.39)), (0.25, Some(2.39)), (2.25, Some(1.79))];
        let s = degraus(&pts, 2.25 + 1.0 / 24.0);
        for (a, b, _) in &s {
            assert!(a[0] == b[0] || a[1] == b[1], "so horizontal ou vertical");
        }
        let tracejados: Vec<bool> = s.iter().map(|t| t.2).collect();
        assert_eq!(tracejados, [false, true, true, false]);
        // sem estoque: lacuna (nada liga ao proximo preco)
        let s = degraus(&[(0.0, Some(1.0)), (0.1, None), (0.2, Some(2.0))], 0.2);
        assert_eq!(s.len(), 1);
    }
}
