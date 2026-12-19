//! Aba Estatisticas: numeros de uso e de funcionamento. Ligada nos Ajustes; sempre
//! comeca desligada (nao e gravada).

use std::time::{Duration, Instant};

use dados::{Banco, Estatisticas};
use eframe::egui::{self, RichText};
use egui_plot::{Bar, BarChart, Plot};
use nucleo::valores::reais;

use super::tema::{AZUL, Paleta, VERDE, VERMELHO, negrito};
use super::{App, Msg};

/// Dias considerados no periodo.
pub const DIAS: i64 = 30;
/// A aba se atualiza sozinha neste intervalo enquanto estiver aberta.
const ATUALIZAR: Duration = Duration::from_secs(30);

/// Estado da aba (fica no App).
#[derive(Default)]
pub struct EstadoEst {
    pub ligada: bool,
    pub dados: Option<Result<Estatisticas, String>>,
    pub pedido_em: Option<Instant>,
    pub carregando: bool,
}

fn data_hora(q: &str) -> String {
    match (q.get(..4), q.get(5..7), q.get(8..10), q.get(11..16)) {
        (Some(a), Some(m), Some(d), Some(h)) => format!("{d}/{m}/{a} {h}"),
        _ => q.to_string(),
    }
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

/// Ultimas linhas de erro do log (mais recente primeiro).
fn erros_do_log(pasta: &std::path::Path, n: usize) -> Vec<String> {
    let t = std::fs::read_to_string(pasta.join(crate::registro::ARQUIVO)).unwrap_or_default();
    t.lines()
        .rev()
        .filter(|l| l.contains("[erro]"))
        .take(n)
        .map(str::to_string)
        .collect()
}

fn cartao(ui: &mut egui::Ui, p: &Paleta, titulo: &str, valor: &str, nota: &str) {
    egui::Frame::new()
        .fill(p.cartao)
        .stroke(egui::Stroke::new(1.0, p.borda))
        .corner_radius(8)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(220.0);
                ui.set_min_height(78.0);
                ui.label(RichText::new(titulo).color(p.fraco));
                ui.label(RichText::new(valor).font(negrito(20.0)).color(p.texto));
                if !nota.is_empty() {
                    ui.add(egui::Label::new(RichText::new(nota).size(12.5).color(p.fraco)).wrap());
                }
            });
        });
}

fn mudanca(m: &Option<dados::Mudanca>) -> (String, String) {
    match m {
        Some((nome, a, n, q)) => {
            let pct = (*n - *a) as f64 * 100.0 / *a as f64;
            (
                format!("{:+.0}%", pct).replace('.', ","),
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
        let desde = (chrono::Local::now() - chrono::Duration::days(DIAS - 1))
            .format("%Y-%m-%d")
            .to_string();
        std::thread::spawn(move || {
            let r = Banco::abrir(&banco).and_then(|b| b.estatisticas(&desde));
            let _ = tx.send(Msg::Estatisticas(r));
            ctx.request_repaint();
        });
    }

    pub(super) fn aba_estatisticas(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: &Paleta) {
        if self.est.pedido_em.is_none_or(|t| t.elapsed() >= ATUALIZAR) {
            self.pedir_estatisticas(ctx);
        }
        ctx.request_repaint_after(ATUALIZAR);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Estatísticas")
                    .font(negrito(20.0))
                    .color(p.texto),
            );
            ui.label(RichText::new(format!("últimos {DIAS} dias")).color(p.fraco));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Atualizar").clicked() {
                    self.pedir_estatisticas(ctx);
                }
            });
        });
        ui.add_space(8.0);
        let e = match &self.est.dados {
            None => {
                ui.label(RichText::new("carregando…").color(p.fraco));
                return;
            }
            Some(Err(e)) => {
                ui.label(RichText::new(format!("Não foi possível ler: {e}")).color(VERMELHO));
                return;
            }
            Some(Ok(e)) => e.clone(),
        };
        egui::ScrollArea::vertical()
            .id_salt("estatisticas")
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("Checagens")
                        .font(negrito(16.0))
                        .color(p.texto),
                );
                ui.horizontal_wrapped(|ui| {
                    cartao(
                        ui,
                        p,
                        "Checagens no período",
                        &e.checagens_periodo.to_string(),
                        &format!("{} desde o início", e.checagens),
                    );
                    let dur = e
                        .duracao_media
                        .map(|d| format!("{d:.1} s").replace('.', ","))
                        .unwrap_or("—".into());
                    cartao(ui, p, "Duração média", &dur, "por checagem");
                    let taxa = if e.pedidos_periodo > 0 {
                        format!(
                            "{:.1}%",
                            e.erros_periodo as f64 * 100.0 / e.pedidos_periodo as f64
                        )
                        .replace('.', ",")
                    } else {
                        "—".into()
                    };
                    cartao(
                        ui,
                        p,
                        "Pedidos sem resposta",
                        &taxa,
                        &format!("{} de {} pedidos", e.erros_periodo, e.pedidos_periodo),
                    );
                    cartao(
                        ui,
                        p,
                        "Checagens que falharam",
                        &e.falhas_periodo.to_string(),
                        "nenhuma loja respondeu",
                    );
                });
                ui.add_space(6.0);
                ui.label(RichText::new("Checagens por dia").color(p.fraco));
                let hoje = chrono::Local::now().date_naive();
                let barras: Vec<Bar> = e
                    .por_dia
                    .iter()
                    .filter_map(|(d, n, _)| {
                        let dia = chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()?;
                        let x = (dia - hoje).num_days() as f64;
                        Some(Bar::new(x, *n as f64).width(0.7).fill(AZUL))
                    })
                    .collect();
                let falhas: Vec<Bar> = e
                    .por_dia
                    .iter()
                    .filter(|(_, _, f)| *f > 0)
                    .filter_map(|(d, _, f)| {
                        let dia = chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()?;
                        let x = (dia - hoje).num_days() as f64;
                        Some(Bar::new(x, *f as f64).width(0.7).fill(VERMELHO))
                    })
                    .collect();
                let grade = ui.visuals().text_color().gamma_multiply(0.12);
                Plot::new("checagens_dia")
                    .height(160.0)
                    .grid_color(grade)
                    .allow_drag(false)
                    .allow_zoom(false)
                    .allow_scroll(false)
                    .include_x(-(DIAS as f64))
                    .include_x(0.5)
                    .include_y(0.0)
                    .x_axis_formatter(move |m, _| {
                        let d = hoje + chrono::Duration::days(m.value.round() as i64);
                        d.format("%d/%m").to_string()
                    })
                    .label_formatter(|h| {
                        let v = match h {
                            egui_plot::HoverPosition::NearDataPoint { position, .. }
                            | egui_plot::HoverPosition::Elsewhere { position } => *position,
                        };
                        let d = chrono::Local::now().date_naive()
                            + chrono::Duration::days(v.x.round() as i64);
                        Some(format!("{}: {:.0}", d.format("%d/%m"), v.y))
                    })
                    .show(ui, |pl| {
                        pl.bar_chart(BarChart::new("checagens", barras).color(AZUL));
                        if !falhas.is_empty() {
                            pl.bar_chart(BarChart::new("falharam", falhas).color(VERMELHO));
                        }
                    });
                ui.add_space(12.0);
                ui.label(RichText::new("Preços").font(negrito(16.0)).color(p.texto));
                ui.horizontal_wrapped(|ui| {
                    cartao(
                        ui,
                        p,
                        "Mudanças de preço",
                        &(e.quedas_periodo + e.altas_periodo).to_string(),
                        &format!("{} quedas · {} altas", e.quedas_periodo, e.altas_periodo),
                    );
                    let (v, n) = mudanca(&e.maior_queda);
                    cartao(ui, p, "Maior queda", &v, &n);
                    let (v, n) = mudanca(&e.maior_alta);
                    cartao(ui, p, "Maior alta", &v, &n);
                    let (v, n) = match &e.mais_mudou {
                        Some((nome, k)) => (k.to_string(), nome.clone()),
                        None => ("—".into(), "nenhuma mudança".into()),
                    };
                    cartao(ui, p, "Produto que mais mudou", &v, &n);
                });
                ui.add_space(12.0);
                ui.label(
                    RichText::new("Produtos, lojas e avisos")
                        .font(negrito(16.0))
                        .color(p.texto),
                );
                ui.horizontal_wrapped(|ui| {
                    cartao(ui, p, "Produtos ativos", &e.produtos_ativos.to_string(), "");
                    cartao(ui, p, "Lojas ativas", &e.lojas_ativas.to_string(), "");
                    cartao(
                        ui,
                        p,
                        "Avisos",
                        &e.avisos.to_string(),
                        &format!("{} não lidos", e.nao_lidos),
                    );
                    cartao(
                        ui,
                        p,
                        "Avisos do Windows",
                        &e.notificados.to_string(),
                        "avisos já notificados",
                    );
                });
                ui.add_space(12.0);
                ui.label(
                    RichText::new("Funcionamento")
                        .font(negrito(16.0))
                        .color(p.texto),
                );
                let pasta = self.banco.parent().map(std::path::Path::to_path_buf);
                let tam = |n: &str| {
                    pasta
                        .as_ref()
                        .and_then(|d| std::fs::metadata(d.join(n)).ok())
                        .map(|m| tamanho(m.len()))
                };
                egui::Grid::new("funcionamento")
                    .num_columns(2)
                    .spacing([24.0, 6.0])
                    .show(ui, |ui| {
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
                                self.banco
                                    .file_name()
                                    .and_then(|n| tam(&n.to_string_lossy()))
                                    .unwrap_or("—".into()),
                            ),
                            (
                                "Log",
                                if crate::registro::ligado() {
                                    tam(crate::registro::ARQUIVO).unwrap_or("vazio".into())
                                } else {
                                    "desligado".into()
                                },
                            ),
                        ];
                        for (k, v) in linhas {
                            ui.label(RichText::new(k).color(p.fraco));
                            ui.label(RichText::new(v).color(p.texto));
                            ui.end_row();
                        }
                    });
                if let Some(d) = &pasta {
                    let erros = erros_do_log(d, 5);
                    ui.add_space(6.0);
                    if erros.is_empty() {
                        ui.label(
                            RichText::new(if crate::registro::ligado() {
                                "Nenhum erro no log"
                            } else {
                                "Ligue o log em Ajustes para ver os erros aqui"
                            })
                            .color(VERDE),
                        );
                    } else {
                        ui.label(RichText::new("Últimos erros").color(p.fraco));
                        for l in erros {
                            ui.label(RichText::new(l).size(12.5).color(VERMELHO));
                        }
                    }
                }
            });
    }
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
}
