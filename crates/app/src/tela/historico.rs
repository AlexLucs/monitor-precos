//! Historico de um produto e comparacao de varios no mesmo grafico.

use std::collections::HashMap;

use dados::{Cartao, PontoSerie};
use eframe::egui::{self, Color32, RichText};
use egui_plot::{HLine, HoverPosition, Legend, Line, LineStyle, Plot, PlotPoints, Points, Text};
use nucleo::valores::reais;

use super::modelo::{Dia, data_curta, dias, por_dia, por_unidade, sigla, unidade};
use super::tema::{AZUL, LARANJA, Paleta, VERDE, VERMELHO, negrito};

pub const PERIODOS: [(i64, &str); 5] = [
    (7, "7 dias"),
    (30, "30 dias"),
    (90, "90 dias"),
    (180, "180 dias"),
    (365, "1 ano"),
];

pub const CORES: [Color32; 8] = [
    AZUL,
    LARANJA,
    VERDE,
    VERMELHO,
    Color32::from_rgb(0x8E, 0x44, 0xAD),
    Color32::from_rgb(0x00, 0x96, 0x88),
    Color32::from_rgb(0xB4, 0x53, 0x09),
    Color32::from_rgb(0x64, 0x74, 0x8B),
];

/// Valor do ponto na escala escolhida, em reais.
fn valor(c: &Cartao, centavos: i64, por_un: bool) -> Option<f64> {
    let v = if por_un {
        por_unidade(c, centavos)?
    } else {
        centavos
    };
    Some(v as f64 / 100.0)
}

/// Linhas em degraus: um trecho por sequencia com preco; degrau com mais de 24 h
/// sem checagem sai tracejado; sem estoque vira lacuna.
fn linhas(
    nome: &str,
    c: &Cartao,
    serie: &[PontoSerie],
    por_un: bool,
    cor: Color32,
    agora: f64,
) -> Vec<Line<'static>> {
    let mut saida = Vec::new();
    let mut trecho: Vec<[f64; 2]> = Vec::new();
    let mut tracejados: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut anterior: Option<(f64, f64)> = None;
    let pts: Vec<(f64, Option<f64>)> = serie
        .iter()
        .filter_map(|p| dias(&p.quando).map(|x| (x, p.menor.and_then(|m| valor(c, m, por_un)))))
        .collect();
    let fechar = |t: &mut Vec<[f64; 2]>, saida: &mut Vec<Line<'static>>, primeiro: bool| {
        // pontos repetidos (segmento de tamanho zero) estragam o desenho da linha
        t.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9);
        if t.len() >= 2 {
            let l = Line::new(
                if primeiro {
                    nome.to_string()
                } else {
                    String::new()
                },
                PlotPoints::new(std::mem::take(t)),
            )
            .color(cor)
            .width(2.0);
            saida.push(l);
        }
        t.clear();
    };
    let mut primeiro = true;
    for (x, v) in pts {
        match v {
            Some(v) => {
                if let Some((xa, va)) = anterior {
                    if x - xa > 1.0 {
                        // lacuna longa: fecha o trecho e liga com tracejado
                        trecho.push([xa, va]);
                        fechar(&mut trecho, &mut saida, primeiro);
                        primeiro = false;
                        tracejados.push(vec![[xa, va], [x, va], [x, v]]);
                    } else {
                        trecho.push([x, va]);
                    }
                }
                trecho.push([x, v]);
                anterior = Some((x, v));
            }
            None => {
                if let Some((_, va)) = anterior {
                    trecho.push([x, va]);
                }
                fechar(&mut trecho, &mut saida, primeiro);
                primeiro = primeiro && saida.is_empty();
                anterior = None;
            }
        }
    }
    fechar(&mut trecho, &mut saida, primeiro);
    // da ultima checagem ate agora: tracejado (preco ainda nao confirmado)
    if let Some((xa, va)) = anterior
        && agora - xa > 1e-4
    {
        tracejados.push(vec![[xa, va], [agora, va]]);
    }
    for t in tracejados {
        saida.push(
            Line::new(String::new(), PlotPoints::new(t))
                .color(cor)
                .width(1.5)
                .style(LineStyle::dashed_loose()),
        );
    }
    saida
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

fn agora_dias() -> f64 {
    dias(&chrono::Local::now().format("%Y-%m-%dT%H:%M").to_string()).unwrap_or(0.0)
}

pub fn grafico_produto(
    ui: &mut egui::Ui,
    c: &Cartao,
    serie: &[PontoSerie],
    por_un: bool,
    p: &Paleta,
) {
    let agora = agora_dias();
    let un = unidade(c).map(sigla).unwrap_or("un");
    let rotulo = if por_un {
        format!("R$/{un}")
    } else {
        "R$".into()
    };
    let pontos: Vec<(f64, f64, &PontoSerie)> = serie
        .iter()
        .filter_map(|s| {
            let x = dias(&s.quando)?;
            let v = valor(c, s.menor?, por_un)?;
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
    let alvo = c.alvo.and_then(|a| valor(c, a, por_un));
    let cor_texto = p.texto;
    Plot::new(("historico", c.barcode.clone()))
        .height(ui.available_height().clamp(220.0, 340.0))
        .x_axis_formatter(|m, _| eixo_data(m.value))
        .y_axis_formatter(move |m, _| format!("{:.2}", m.value).replace('.', ","))
        .label_formatter(move |h| {
            let v = posicao(h);
            Some(format!("{} · {} {:.2}", eixo_data(v.x), rotulo, v.y).replace('.', ","))
        })
        .allow_scroll(false)
        .show(ui, |pl| {
            for l in linhas(&c.nome, c, serie, por_un, AZUL, agora) {
                pl.line(l);
            }
            if let Some(a) = alvo {
                pl.hline(
                    HLine::new("alvo", a)
                        .color(VERDE)
                        .style(LineStyle::dashed_dense()),
                );
            }
            for (ponto, cor, txt) in [(menor, VERDE, "menor"), (maior, VERMELHO, "maior")] {
                if let Some((x, v, s)) = ponto {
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
                            .size(12.0),
                        )
                        // perto da borda direita o rotulo vai para a esquerda do ponto
                        .anchor(if *x > x0 + 0.75 * (x1 - x0) {
                            egui::Align2::RIGHT_BOTTOM
                        } else {
                            egui::Align2::LEFT_BOTTOM
                        }),
                    );
                }
            }
        });
}

pub fn grafico_comparar(ui: &mut egui::Ui, itens: &[(&Cartao, &[PontoSerie])]) {
    let agora = agora_dias();
    Plot::new("comparar")
        .legend(Legend::default())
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
                for l in linhas(&c.nome, c, s, true, CORES[i % CORES.len()], agora) {
                    pl.line(l);
                }
            }
        });
}

pub fn tabela(ui: &mut egui::Ui, c: &Cartao, serie: &[PontoSerie], p: &Paleta) {
    let dias_: Vec<Dia> = por_dia(serie);
    let r = |v: Option<i64>| {
        v.map(|v| format!("R$ {}", reais(v)))
            .unwrap_or("sem estoque".into())
    };
    egui::ScrollArea::vertical()
        .id_salt(("tabela", c.barcode.clone()))
        .show(ui, |ui| {
            egui::Grid::new(("grade", c.barcode.clone()))
                .striped(true)
                .num_columns(5)
                .spacing([24.0, 6.0])
                .show(ui, |ui| {
                    for t in ["Dia", "Menor", "Maior", "Último", "Checagens"] {
                        ui.label(RichText::new(t).font(negrito(12.0)).color(p.fraco));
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
        });
}

/// Pede as series que faltam; devolve as que ja estao carregadas.
pub fn series_de<'a>(
    bcs: &[String],
    series: &'a HashMap<String, Vec<PontoSerie>>,
) -> Vec<Option<&'a Vec<PontoSerie>>> {
    bcs.iter().map(|b| series.get(b)).collect()
}
