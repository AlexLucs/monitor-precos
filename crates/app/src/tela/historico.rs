//! Historico de um produto e comparacao de varios no mesmo grafico.

use dados::{Cartao, PontoSerie, PrecosLojas};
use eframe::egui::{self, Color32, RichText};
use egui_plot::{
    FilledArea, HLine, HoverPosition, Line, LineStyle, Plot, PlotPoints, Points, Text,
};
use nucleo::valores::{Escala, Unidade, data_hora, reais};

use super::modelo::{Dia, data_curta, dias, escala, por_dia, por_escala, unidade};
use super::tema::{AZUL, LARANJA, Paleta, negrito};

pub const PERIODOS: [(i64, &str); 5] = [
    (7, "7 dias"),
    (30, "30 dias"),
    (90, "90 dias"),
    (180, "180 dias"),
    (365, "1 ano"),
];

/// Cores das linhas da comparacao; a primeira e a segunda mudam com o tema.
const CORES: [Color32; 8] = [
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

/// Valor do ponto na escala escolhida (None = preco da embalagem), em reais.
fn valor(c: &Cartao, centavos: i64, esc: Option<Escala>) -> Option<f64> {
    let v = match esc {
        Some(e) => por_escala(c, centavos, e)?,
        None => centavos,
    };
    Some(v as f64 / 100.0)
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

fn posicao(h: &HoverPosition<'_>) -> egui_plot::PlotPoint {
    match h {
        HoverPosition::NearDataPoint { position, .. } | HoverPosition::Elsewhere { position } => {
            *position
        }
    }
}

/// Ponto que pode ser marcado com clique: (x, y, rotulo).
type Alvo = (f64, f64, String);

/// Ponto mais proximo do clique, se estiver a ate `raio` pixels.
pub fn mais_perto(
    alvos: &[Alvo],
    clique: egui::Pos2,
    tela: impl Fn(f64, f64) -> egui::Pos2,
    raio: f32,
) -> Option<usize> {
    alvos
        .iter()
        .enumerate()
        .map(|(i, a)| (i, tela(a.0, a.1).distance(clique)))
        .filter(|(_, d)| *d <= raio)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// Desenha o ponto marcado (guardado na memoria da tela) dentro do grafico. O texto
/// fica numa linha acima do grafico (nada escrito por cima das linhas).
fn desenhar_marcado(pl: &mut egui_plot::PlotUi<'_>, id: egui::Id, cor: Color32) {
    let marcado: Option<Alvo> = pl.ctx().data(|d| d.get_temp(id));
    if let Some((x, y, _)) = marcado {
        pl.points(
            Points::new(String::new(), vec![[x, y]])
                .radius(6.0)
                .color(cor),
        );
    }
}

/// Linha acima do grafico com o ponto marcado (ou a dica de clicar).
fn linha_marcado(ui: &mut egui::Ui, id: egui::Id, p_texto: Color32, p_fraco: Color32) {
    let marcado: Option<Alvo> = ui.ctx().data(|d| d.get_temp(id));
    match marcado {
        Some((_, _, t)) => ui.label(RichText::new(t).font(negrito(14.0)).color(p_texto)),
        None => ui.label(
            RichText::new("Clique num ponto do gráfico para ver o preço, a data e a hora")
                .color(p_fraco),
        ),
    };
}

/// Depois do grafico: clique perto de um ponto marca; longe desmarca.
fn tratar_clique(r: &egui_plot::PlotResponse<()>, id: egui::Id, alvos: &[Alvo]) {
    if !r.response.clicked() {
        return;
    }
    let Some(pos) = r.response.interact_pointer_pos() else {
        return;
    };
    let t = &r.transform;
    let i = mais_perto(
        alvos,
        pos,
        |x, y| t.position_from_point(&egui_plot::PlotPoint::new(x, y)),
        14.0,
    );
    r.response.ctx.data_mut(|d| match i {
        Some(i) => {
            d.insert_temp(id, alvos[i].clone());
        }
        None => d.remove::<Alvo>(id),
    });
}

/// Grade quase invisivel.
fn cor_grade(ui: &egui::Ui) -> Color32 {
    ui.visuals().text_color().gamma_multiply(0.12)
}

fn agora_dias() -> f64 {
    dias(&chrono::Local::now().format("%Y-%m-%dT%H:%M").to_string()).unwrap_or(0.0)
}

pub fn grafico_produto(
    ui: &mut egui::Ui,
    c: &Cartao,
    serie: &[PontoSerie],
    esc: Option<Escala>,
    p: &Paleta,
) -> Option<i64> {
    let agora = agora_dias();
    let rotulo = match esc {
        Some(e) => format!("R$/{}", e.sigla()),
        None => "R$".into(),
    };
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
    let id = egui::Id::unique(("marcado", c.barcode.as_str(), esc));
    let alvos: Vec<Alvo> = pontos
        .iter()
        .map(|(x, v, s)| {
            (
                *x,
                *v,
                format!(
                    "R$ {} · {}",
                    reais((*v * 100.0).round() as i64),
                    data_hora(&s.quando)
                ),
            )
        })
        .collect();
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
    linha_marcado(ui, id, p.texto, p.fraco);
    let r = Plot::new(("historico", c.barcode.clone()))
        .grid_color(grade)
        .show_background(false)
        .set_margin_fraction(egui::vec2(0.01, 0.0))
        .height(270.0)
        .x_axis_formatter(|m, _| eixo_data(m.value))
        .y_axis_formatter(move |m, _| format!("{:.2}", m.value).replace('.', ","))
        .label_formatter(move |h| {
            let v = posicao(h);
            Some(format!("{} · {} {:.2}", eixo_data(v.x), rotulo, v.y).replace('.', ","))
        })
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
            let marcado_x = pl.ctx().data(|d| d.get_temp::<Alvo>(id)).map(|a| a.0);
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
            desenhar_marcado(pl, id, cor_texto);
        });
    tratar_clique(&r, id, &alvos);
    // checagem do ponto marcado (None = nenhum marcado)
    let marcado: Option<Alvo> = r.response.ctx.data(|d| d.get_temp(id));
    marcado.and_then(|(x, y, _)| {
        pontos
            .iter()
            .find(|(px, pv, _)| *px == x && *pv == y)
            .map(|(_, _, s)| s.checagem)
    })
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
        ui.label(RichText::new("Nenhuma loja tinha o produto nesta checagem").color(p.fraco));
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
    p: &Paleta,
) {
    let agora = agora_dias();
    let id = egui::Id::unique(("marcado_comparar", esc));
    let alvos: Vec<Alvo> = itens
        .iter()
        .flat_map(|(c, s)| {
            s.iter().filter_map(move |p| {
                let x = dias(&p.quando)?;
                let v = valor(c, p.menor?, esc)?;
                Some((
                    x,
                    v,
                    format!(
                        "{} · R$ {} · {}",
                        c.nome,
                        reais((v * 100.0).round() as i64),
                        data_hora(&p.quando)
                    ),
                ))
            })
        })
        .collect();
    let cor_texto = p.texto;
    let grade = cor_grade(ui);
    linha_marcado(ui, id, p.texto, p.fraco);
    let r = Plot::new("comparar")
        .grid_color(grade)
        .show_background(false)
        .height(320.0)
        .x_axis_formatter(|m, _| eixo_data(m.value))
        .y_axis_formatter(|m, _| format!("{:.2}", m.value).replace('.', ","))
        .label_formatter(|h| {
            let nome = match h {
                HoverPosition::NearDataPoint { plot_name, .. } => *plot_name,
                HoverPosition::Elsewhere { .. } => "",
            };
            let v = posicao(h);
            Some(format!("{nome}\n{} · R$ {:.2}", eixo_data(v.x), v.y).replace('.', ","))
        })
        .allow_scroll(false)
        .show(ui, |pl| {
            for (i, (c, s)) in itens.iter().enumerate() {
                for l in linhas(&c.nome, c, s, esc, cor_da_linha(i, p), agora) {
                    pl.line(l);
                }
            }
            desenhar_marcado(pl, id, cor_texto);
        });
    tratar_clique(&r, id, &alvos);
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

pub fn tabela(ui: &mut egui::Ui, c: &Cartao, serie: &[PontoSerie], p: &Paleta) {
    quadro_tabela(ui, p, "tabela_dias", |ui| {
        ui.label(
            RichText::new("Dia a dia")
                .font(negrito(14.0))
                .color(p.texto),
        );
        conteudo_dias(ui, c, serie, p)
    });
}

fn conteudo_dias(ui: &mut egui::Ui, c: &Cartao, serie: &[PontoSerie], p: &Paleta) {
    let dias_: Vec<Dia> = por_dia(serie);
    let r = |v: Option<i64>| {
        v.map(|v| format!("R$ {}", reais(v)))
            .unwrap_or("sem estoque".into())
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
                ui.label(r(d.menor));
                ui.label(r(d.maior));
                ui.label(r(d.ultimo));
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

    #[test]
    fn clique_marca_so_o_ponto_mais_perto() {
        let alvos: Vec<Alvo> = vec![(0.0, 0.0, "a".into()), (10.0, 0.0, "b".into())];
        let tela = |x: f64, y: f64| egui::pos2(x as f32 * 10.0, y as f32);
        assert_eq!(
            mais_perto(&alvos, egui::pos2(95.0, 3.0), tela, 14.0),
            Some(1)
        );
        assert_eq!(
            mais_perto(&alvos, egui::pos2(4.0, 0.0), tela, 14.0),
            Some(0)
        );
        assert_eq!(mais_perto(&alvos, egui::pos2(50.0, 0.0), tela, 14.0), None);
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
