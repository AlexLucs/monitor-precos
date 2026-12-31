//! Aba Estatisticas: numeros de uso e de funcionamento. Se atualiza so enquanto esta aberta.

use std::time::{Duration, Instant};

use dados::{Banco, Estatisticas};
use eframe::egui::{self, Color32, RichText};
use egui_plot::{Bar, BarChart, Plot};
use nucleo::valores::{contar, data_hora, reais};

use super::pecas;
use super::tema::{Paleta, negrito};
use super::{App, Msg};

/// Periodos oferecidos (dias); o padrao e 30.
pub const PERIODOS: [i64; 4] = [7, 15, 30, 90];
pub const DIAS_PADRAO: i64 = 30;
/// Folga acima da coluna mais alta para o texto do ponto caber no grafico.
const FOLGA_TOPO: f64 = 1.3;
/// A aba se atualiza sozinha neste intervalo enquanto estiver aberta.
const ATUALIZAR: Duration = Duration::from_secs(30);

/// Estado da aba (fica no App).
#[derive(Default)]
pub struct EstadoEst {
    /// Dias do periodo (0 = ainda nao escolhido, vale o padrao).
    pub dias: i64,
    /// Dia clicado no grafico: os cartoes mostram so ele.
    pub dia: Option<chrono::NaiveDate>,
    pub dados: Option<Result<Box<Pacote>, String>>,
    pub pedido_em: Option<Instant>,
    pub carregando: bool,
}

/// O que a aba mostra: o periodo (grafico) e, com um dia clicado, os numeros dele.
#[derive(Debug, Clone)]
pub struct Pacote {
    pub dias: i64,
    pub periodo: Estatisticas,
    pub dia: Option<(chrono::NaiveDate, Estatisticas)>,
}

impl EstadoEst {
    pub fn dias(&self) -> i64 {
        if self.dias > 0 {
            self.dias
        } else {
            DIAS_PADRAO
        }
    }
}

const FOLGA_NUMEROS: f32 = 16.0;

/// Colunas de numeros que cabem na largura (de 2 a 5) e a largura de cada uma.
fn grade_numeros(largura: f32) -> (usize, f32) {
    let n = ((largura / 175.0).floor() as usize).clamp(2, 5);
    (n, (largura - FOLGA_NUMEROS * (n as f32 - 1.0)) / n as f32)
}

fn qtd(n: i64, um: &str, varios: &str) -> String {
    contar(usize::try_from(n).unwrap_or(0), um, varios)
}

/// "3 min", "2 h 5 min", "4 dias 3 h".
pub fn duracao(s: u64) -> String {
    let (d, h, m) = (s / 86_400, s % 86_400 / 3600, s % 3600 / 60);
    match (d, h) {
        (0, 0) => format!("{m} min"),
        (0, _) => format!("{h} h {m} min"),
        _ => format!("{d} {} {h} h", if d == 1 { "dia" } else { "dias" }),
    }
}

/// Tamanho legivel: "812 KB", "3,4 MB".
pub fn tamanho(b: u64) -> String {
    if b < 1024 * 1024 {
        format!("{} KB", b.div_ceil(1024))
    } else {
        format!("{:.1} MB", b as f64 / 1024.0 / 1024.0).replace('.', ",")
    }
}

/// Numeros principais numa faixa so, em colunas que ocupam a largura toda.
fn numeros(ui: &mut egui::Ui, p: &Paleta, itens: &[(String, String, String)]) {
    pecas::quadro(p)
        .inner_margin(egui::Margin::symmetric(16, 12))
        .show(ui, |ui| {
            let (n, w) = grade_numeros(ui.available_width());
            ui.set_width(ui.available_width());
            for (i, linha) in itens.chunks(n).enumerate() {
                if i > 0 {
                    ui.add_space(8.0);
                }
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = FOLGA_NUMEROS;
                    for (t, v, nota) in linha {
                        ui.vertical(|ui| {
                            ui.set_width(w);
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(RichText::new(t).size(13.0).color(p.fraco));
                            ui.label(RichText::new(v).font(negrito(22.0)).color(p.texto));
                            ui.label(RichText::new(nota).size(12.5).color(p.fraco));
                        });
                    }
                });
            }
        });
    ui.add_space(6.0);
}

fn c3(t: &str, v: impl Into<String>, n: impl Into<String>) -> (String, String, String) {
    (t.to_string(), v.into(), n.into())
}

/// Maior queda ou maior alta, com a variacao em destaque.
fn destaque(ui: &mut egui::Ui, p: &Paleta, titulo: &str, m: &Option<dados::Mudanca>, cor: Color32) {
    let (valor, nota) = mudanca(m);
    pecas::quadro(p)
        .inner_margin(egui::Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.set_min_height(48.0);
                let cor = if m.is_some() { cor } else { p.fraco };
                ui.label(RichText::new(valor).font(negrito(26.0)).color(cor));
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(RichText::new(titulo).font(negrito(14.0)).color(p.texto));
                    ui.label(RichText::new(nota).size(13.0).color(p.fraco));
                });
            });
        });
    ui.add_space(6.0);
}

fn mudanca(m: &Option<dados::Mudanca>) -> (String, String) {
    match m {
        Some((nome, a, n, q)) => {
            let pct = (*n - *a) as f64 * 100.0 / *a as f64;
            (
                format!("{pct:+.0}%").replace('-', "−"),
                format!(
                    "{nome}: R$ {} → R$ {} ({})",
                    reais(*a),
                    reais(*n),
                    data_hora(q)
                ),
            )
        }
        None => ("—".into(), "nenhuma no período".into()),
    }
}

impl App {
    fn pedir_estatisticas(&mut self, ctx: &egui::Context) {
        if self.est.carregando {
            return;
        }
        self.est.carregando = true;
        self.est.pedido_em = Some(Instant::now());
        let (tx, banco, ctx) = (self.tx.clone(), self.banco.clone(), ctx.clone());
        let (dias, dia) = (self.est.dias(), self.est.dia);
        let hoje = chrono::Local::now().date_naive();
        let desde = (hoje - chrono::Duration::days(dias - 1))
            .format("%Y-%m-%d")
            .to_string();
        let ate = hoje.format("%Y-%m-%d").to_string();
        std::thread::spawn(move || {
            let r = Banco::abrir(&banco).and_then(|b| {
                let periodo = b.estatisticas(&desde, &ate)?;
                let dia = match dia {
                    Some(d) => {
                        let t = d.format("%Y-%m-%d").to_string();
                        Some((d, b.estatisticas(&t, &t)?))
                    }
                    None => None,
                };
                Ok(Box::new(Pacote { dias, periodo, dia }))
            });
            let _ = tx.send(Msg::Estatisticas(r));
            ctx.request_repaint();
        });
    }

    pub(super) fn aba_estatisticas(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: &Paleta) {
        if self.visivel && self.est.pedido_em.is_none_or(|t| t.elapsed() >= ATUALIZAR) {
            self.pedir_estatisticas(ctx);
        }
        ctx.request_repaint_after(ATUALIZAR);
        let mut mudou = false;
        let sub = match self.est.dia {
            Some(d) => format!("dia {}", d.format("%d/%m/%Y")),
            None => format!("últimos {} dias", self.est.dias()),
        };
        pecas::titulo(ui, p, "Estatísticas", &sub, |ui| {
            if self.est.dia.is_some() && ui.button("× ver período todo").clicked() {
                self.est.dia = None;
                mudou = true;
            }
            let itens = PERIODOS.map(|d| {
                (
                    d,
                    if d == 7 {
                        "1 semana".to_string()
                    } else {
                        format!("{d} dias")
                    },
                )
            });
            let mut dias = self.est.dias();
            if pecas::opcoes(ui, p, &mut dias, &itens) {
                self.est.dias = dias;
                self.est.dia = None;
                mudou = true;
            }
            if ui.button("Atualizar").clicked() {
                mudou = true;
            }
        });
        let pacote = match &self.est.dados {
            None => {
                ui.label(RichText::new("carregando…").color(p.fraco));
                return;
            }
            Some(Err(e)) => {
                ui.label(RichText::new(format!("Não foi possível ler: {e}")).color(p.vermelho));
                return;
            }
            Some(Ok(e)) => e.clone(),
        };
        let dias = pacote.dias;
        // cartoes: do dia clicado (se ja chegou) ou do periodo
        let e = match (&pacote.dia, self.est.dia) {
            (Some((d, x)), Some(sel)) if *d == sel => x.clone(),
            _ => pacote.periodo.clone(),
        };
        let do_periodo = if self.est.dia.is_some() {
            "no dia"
        } else {
            "no período"
        };
        let mut rect_grafico = egui::Rect::NOTHING;
        let mut clicou_dia: Option<chrono::NaiveDate> = None;
        let total = ui.available_width();
        super::ate_a_borda(ui, 0.0, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("estatisticas")
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.set_max_width(total);
                    let dur = e
                        .duracao_media
                        .map(|d| format!("{d:.1} s").replace('.', ","))
                        .unwrap_or("—".into());
                    let taxa = if e.pedidos_periodo > 0 {
                        format!(
                            "{:.1}%",
                            e.erros_periodo as f64 * 100.0 / e.pedidos_periodo as f64
                        )
                        .replace('.', ",")
                    } else {
                        "—".into()
                    };
                    let mais_mudou = match &e.mais_mudou {
                        Some((nome, k)) => format!("mais mudou: {nome} ({k})"),
                        None => "nenhuma mudança".into(),
                    };
                    numeros(
                        ui,
                        p,
                        &[
                            c3(
                                &format!("Checagens {do_periodo}"),
                                e.checagens_periodo.to_string(),
                                format!("{} desde o início", e.checagens),
                            ),
                            c3("Duração média", dur, "por checagem"),
                            c3(
                                "Pedidos sem resposta",
                                taxa,
                                format!("{} de {} pedidos", e.erros_periodo, e.pedidos_periodo),
                            ),
                            c3(
                                "Checagens que falharam",
                                e.falhas_periodo.to_string(),
                                "nenhuma loja respondeu",
                            ),
                            c3(
                                "Mudanças de preço",
                                (e.quedas_periodo + e.altas_periodo).to_string(),
                                format!(
                                    "{} · {}\n{mais_mudou}",
                                    qtd(e.quedas_periodo, "queda", "quedas"),
                                    qtd(e.altas_periodo, "alta", "altas")
                                ),
                            ),
                        ],
                    );
                    pecas::quadro(p)
                        .inner_margin(egui::Margin::symmetric(16, 12))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new("Checagens por dia")
                                        .font(negrito(16.0))
                                        .color(p.texto),
                                );
                                ui.label(
                                    RichText::new("clique num dia para ver só ele")
                                        .size(13.0)
                                        .color(p.fraco),
                                );
                            });
                            let hoje = chrono::Local::now().date_naive();
                            let sel = self.est.dia.map(|d| (d - hoje).num_days() as f64);
                            let largura = if dias > 45 { 0.8 } else { 0.7 };
                            let cor = |x: f64, c: egui::Color32| {
                                if sel.is_some_and(|s| s != x) {
                                    c.gamma_multiply(0.35)
                                } else {
                                    c
                                }
                            };
                            let mut maior = 1.0_f64;
                            let barras: Vec<Bar> = pacote
                                .periodo
                                .por_dia
                                .iter()
                                .filter_map(|(d, n, _)| {
                                    let dia =
                                        chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()?;
                                    let x = (dia - hoje).num_days() as f64;
                                    maior = maior.max(*n as f64);
                                    Some(
                                        Bar::new(x, *n as f64).width(largura).fill(cor(x, p.preco)),
                                    )
                                })
                                .collect();
                            let falhas: Vec<Bar> = pacote
                                .periodo
                                .por_dia
                                .iter()
                                .filter(|(_, _, f)| *f > 0)
                                .filter_map(|(d, _, f)| {
                                    let dia =
                                        chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()?;
                                    let x = (dia - hoje).num_days() as f64;
                                    Some(
                                        Bar::new(x, *f as f64)
                                            .width(largura)
                                            .fill(cor(x, p.vermelho)),
                                    )
                                })
                                .collect();
                            let grade = ui.visuals().text_color().gamma_multiply(0.12);
                            let r = Plot::new("checagens_dia")
                                .height(180.0)
                                .show_background(false)
                                .grid_color(grade)
                                .allow_drag(false)
                                .allow_zoom(false)
                                .allow_scroll(false)
                                .allow_boxed_zoom(false)
                                .allow_double_click_reset(false)
                                .include_x(-(dias as f64) + 0.5)
                                .include_x(0.5)
                                .include_y(0.0)
                                .include_y(maior * FOLGA_TOPO)
                                .x_axis_formatter(move |m, _| {
                                    let d = hoje + chrono::Duration::days(m.value.round() as i64);
                                    d.format("%d/%m").to_string()
                                })
                                .label_formatter(|h| {
                                    let v = match h {
                                        egui_plot::HoverPosition::NearDataPoint {
                                            position,
                                            ..
                                        }
                                        | egui_plot::HoverPosition::Elsewhere { position } => {
                                            *position
                                        }
                                    };
                                    let d = chrono::Local::now().date_naive()
                                        + chrono::Duration::days(v.x.round() as i64);
                                    Some(format!("{}: {:.0}", d.format("%d/%m"), v.y.max(0.0)))
                                })
                                .show(ui, |pl| {
                                    pl.bar_chart(BarChart::new("checagens", barras).color(p.preco));
                                    if !falhas.is_empty() {
                                        pl.bar_chart(
                                            BarChart::new("falharam", falhas).color(p.vermelho),
                                        );
                                    }
                                    if pl.response().clicked() {
                                        pl.pointer_coordinate()
                                    } else {
                                        None
                                    }
                                });
                            rect_grafico = r.response.rect;
                            if let Some(pt) = r.inner {
                                let x = pt.x.round() as i64;
                                if (-(dias - 1)..=0).contains(&x) {
                                    clicou_dia = Some(hoje + chrono::Duration::days(x));
                                }
                            }
                        });
                    ui.add_space(6.0);
                    let queda =
                        |ui: &mut egui::Ui| destaque(ui, p, "Maior queda", &e.maior_queda, p.verde);
                    let alta = |ui: &mut egui::Ui| {
                        destaque(ui, p, "Maior alta", &e.maior_alta, p.vermelho)
                    };
                    ui.spacing_mut().item_spacing.x = 12.0;
                    if total >= 860.0 {
                        ui.columns(2, |c| {
                            queda(&mut c[0]);
                            alta(&mut c[1]);
                        });
                        ui.columns(2, |c| {
                            contagens(&mut c[0], p, &e);
                            self.erros_log(&mut c[0], p);
                            self.funcionamento(&mut c[1], p, &e);
                        });
                    } else {
                        queda(ui);
                        alta(ui);
                        contagens(ui, p, &e);
                        self.funcionamento(ui, p, &e);
                        self.erros_log(ui, p);
                    }
                    ui.add_space(8.0);
                });
        });
        // clique na coluna escolhe o dia; clique fora do grafico volta ao periodo
        if let Some(d) = clicou_dia {
            if self.est.dia != Some(d) {
                self.est.dia = Some(d);
                mudou = true;
            }
        } else if self.est.dia.is_some()
            && ui.input(|i| {
                i.pointer.primary_clicked()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|q| !rect_grafico.contains(q))
            })
            && !mudou
        {
            self.est.dia = None;
            mudou = true;
        }
        if mudou {
            self.est.pedido_em = None;
            self.pedir_estatisticas(ctx);
        }
    }

    fn funcionamento(&self, ui: &mut egui::Ui, p: &Paleta, e: &Estatisticas) {
        let disco = self.disco.dados.as_ref();
        pecas::grupo(ui, p, "Funcionamento", |ui| {
            let linhas = [
                ("Versão", env!("CARGO_PKG_VERSION").to_string()),
                ("Aberto há", duracao(self.iniciado.elapsed().as_secs())),
                (
                    "Próxima checagem",
                    self.proxima
                        .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
                        .map(|t| {
                            t.with_timezone(&chrono::Local)
                                .format("%d/%m %H:%M")
                                .to_string()
                        })
                        .unwrap_or("—".into()),
                ),
                (
                    "Primeira checagem",
                    e.primeira.as_deref().map(data_hora).unwrap_or("—".into()),
                ),
                (
                    "Banco de dados",
                    disco
                        .and_then(|d| d.tam_banco)
                        .map(tamanho)
                        .unwrap_or("—".into()),
                ),
                (
                    "Log",
                    if crate::registro::ligado() {
                        disco
                            .and_then(|d| d.tam_log)
                            .map(tamanho)
                            .unwrap_or("vazio".into())
                    } else {
                        "desligado".into()
                    },
                ),
            ];
            for (k, v) in linhas {
                pecas::par(ui, p, k, &v);
            }
        });
    }

    fn erros_log(&self, ui: &mut egui::Ui, p: &Paleta) {
        let Some(d) = &self.disco.dados else {
            return;
        };
        let erros = &d.erros;
        pecas::grupo(ui, p, "Últimos erros", |ui| {
            pecas::divisa(ui, p);
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(16, 10))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    if !erros.is_empty() {
                        for l in erros {
                            ui.add(
                                egui::Label::new(RichText::new(l).size(12.5).color(p.vermelho))
                                    .wrap(),
                            );
                        }
                    } else if crate::registro::ligado() {
                        ui.label(RichText::new("Nenhum erro no log").color(p.verde));
                    } else {
                        ui.label(
                            RichText::new("Ligue o log em Ajustes para ver os erros aqui")
                                .color(p.fraco),
                        );
                    }
                });
        });
    }
}

fn contagens(ui: &mut egui::Ui, p: &Paleta, e: &Estatisticas) {
    pecas::grupo(ui, p, "Produtos, lojas e avisos", |ui| {
        pecas::par(ui, p, "Produtos ativos", &e.produtos_ativos.to_string());
        pecas::par(ui, p, "Lojas ativas", &e.lojas_ativas.to_string());
        let avisos = format!(
            "{} ({})",
            e.avisos,
            qtd(e.nao_lidos, "não lido", "não lidos")
        );
        pecas::par(ui, p, "Avisos", &avisos);
        pecas::par(
            ui,
            p,
            "Avisos já notificados no Windows",
            &e.notificados.to_string(),
        );
    });
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn textos_de_duracao_e_tamanho() {
        assert_eq!(duracao(120), "2 min");
        assert_eq!(duracao(3600 + 300), "1 h 5 min");
        assert_eq!(duracao(86_400 + 7200), "1 dia 2 h");
        assert_eq!(duracao(3 * 86_400), "3 dias 0 h");
        assert_eq!(tamanho(1000), "1 KB");
        assert_eq!(tamanho(3 * 1024 * 1024 + 400 * 1024), "3,4 MB");
    }

    #[test]
    fn numeros_ocupam_a_largura() {
        assert_eq!(grade_numeros(320.0).0, 2);
        assert_eq!(grade_numeros(720.0).0, 4);
        assert_eq!(grade_numeros(2000.0).0, 5);
        let (n, w) = grade_numeros(1000.0);
        assert!((w * n as f32 + FOLGA_NUMEROS * (n as f32 - 1.0) - 1000.0).abs() < 0.5);
    }
}
