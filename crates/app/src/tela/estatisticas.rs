//! Aba Estatisticas: numeros de uso e de funcionamento. Ligada nos Ajustes; sempre
//! comeca desligada (nao e gravada).

use std::time::{Duration, Instant};

use dados::{Banco, Estatisticas};
use eframe::egui::{self, RichText};
use egui_plot::{Bar, BarChart, Plot};
use nucleo::valores::reais;

use super::tema::{AZUL, Paleta, VERDE, VERMELHO, negrito};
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
    pub ligada: bool,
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

/// Colunas de cartoes que cabem na largura (de 2 a 4) e a largura de cada um.
pub fn grade_cartoes(largura: f32) -> (usize, f32) {
    let n = ((largura / 240.0).floor() as usize).clamp(2, 4);
    let w = (largura - 12.0 * (n as f32 - 1.0)) / n as f32 - 26.0;
    (n, w.max(120.0))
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

/// Varios cartoes em grade que ocupa a largura toda.
fn cartoes(ui: &mut egui::Ui, p: &Paleta, itens: &[(String, String, String)]) {
    let (n, w) = grade_cartoes(ui.available_width());
    for linha in itens.chunks(n) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            for (t, v, nota) in linha {
                cartao(ui, p, w, t, v, nota);
            }
        });
        ui.add_space(6.0);
    }
}

fn c3(t: &str, v: impl Into<String>, n: impl Into<String>) -> (String, String, String) {
    (t.to_string(), v.into(), n.into())
}

fn cartao(ui: &mut egui::Ui, p: &Paleta, largura: f32, titulo: &str, valor: &str, nota: &str) {
    egui::Frame::new()
        .fill(p.cartao)
        .stroke(egui::Stroke::new(1.0, p.borda))
        .corner_radius(8)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(largura);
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
        if self.est.pedido_em.is_none_or(|t| t.elapsed() >= ATUALIZAR) {
            self.pedir_estatisticas(ctx);
        }
        ctx.request_repaint_after(ATUALIZAR);
        let mut mudou = false;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Estatísticas")
                    .font(negrito(20.0))
                    .color(p.texto),
            );
            match self.est.dia {
                Some(d) => {
                    ui.label(
                        RichText::new(format!("dia {}", d.format("%d/%m/%Y")))
                            .strong()
                            .color(AZUL),
                    );
                    if ui.link("× ver período todo").clicked() {
                        self.est.dia = None;
                        mudou = true;
                    }
                }
                None => {
                    ui.label(
                        RichText::new(format!("últimos {} dias", self.est.dias())).color(p.fraco),
                    );
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Atualizar").clicked() {
                    mudou = true;
                }
                ui.add_space(12.0);
                for d in PERIODOS.iter().rev() {
                    let txt = if *d == 7 {
                        "1 semana".to_string()
                    } else {
                        format!("{d} dias")
                    };
                    if ui.selectable_label(self.est.dias() == *d, txt).clicked()
                        && self.est.dias() != *d
                    {
                        self.est.dias = *d;
                        self.est.dia = None;
                        mudou = true;
                    }
                }
            });
        });
        ui.add_space(8.0);
        let pacote = match &self.est.dados {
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
        egui::ScrollArea::vertical()
            .id_salt("estatisticas")
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("Checagens")
                        .font(negrito(16.0))
                        .color(p.texto),
                );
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
                cartoes(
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
                    ],
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Checagens por dia (clique num dia para ver só ele)")
                        .color(p.fraco),
                );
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
                        let dia = chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()?;
                        let x = (dia - hoje).num_days() as f64;
                        maior = maior.max(*n as f64);
                        Some(Bar::new(x, *n as f64).width(largura).fill(cor(x, AZUL)))
                    })
                    .collect();
                let falhas: Vec<Bar> = pacote
                    .periodo
                    .por_dia
                    .iter()
                    .filter(|(_, _, f)| *f > 0)
                    .filter_map(|(d, _, f)| {
                        let dia = chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()?;
                        let x = (dia - hoje).num_days() as f64;
                        Some(Bar::new(x, *f as f64).width(largura).fill(cor(x, VERMELHO)))
                    })
                    .collect();
                let grade = ui.visuals().text_color().gamma_multiply(0.12);
                let r = Plot::new("checagens_dia")
                    .height(180.0)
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
                            egui_plot::HoverPosition::NearDataPoint { position, .. }
                            | egui_plot::HoverPosition::Elsewhere { position } => *position,
                        };
                        let d = chrono::Local::now().date_naive()
                            + chrono::Duration::days(v.x.round() as i64);
                        Some(format!("{}: {:.0}", d.format("%d/%m"), v.y.max(0.0)))
                    })
                    .show(ui, |pl| {
                        pl.bar_chart(BarChart::new("checagens", barras).color(AZUL));
                        if !falhas.is_empty() {
                            pl.bar_chart(BarChart::new("falharam", falhas).color(VERMELHO));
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
                ui.add_space(12.0);
                ui.label(RichText::new("Preços").font(negrito(16.0)).color(p.texto));
                let (vq, nq) = mudanca(&e.maior_queda);
                let (va, na) = mudanca(&e.maior_alta);
                let (vm, nm) = match &e.mais_mudou {
                    Some((nome, k)) => (k.to_string(), nome.clone()),
                    None => ("—".into(), "nenhuma mudança".into()),
                };
                cartoes(
                    ui,
                    p,
                    &[
                        c3(
                            "Mudanças de preço",
                            (e.quedas_periodo + e.altas_periodo).to_string(),
                            format!("{} quedas · {} altas", e.quedas_periodo, e.altas_periodo),
                        ),
                        c3("Maior queda", vq, nq),
                        c3("Maior alta", va, na),
                        c3("Produto que mais mudou", vm, nm),
                    ],
                );
                ui.add_space(12.0);
                ui.label(
                    RichText::new("Produtos, lojas e avisos")
                        .font(negrito(16.0))
                        .color(p.texto),
                );
                cartoes(
                    ui,
                    p,
                    &[
                        c3("Produtos ativos", e.produtos_ativos.to_string(), ""),
                        c3("Lojas ativas", e.lojas_ativas.to_string(), ""),
                        c3(
                            "Avisos",
                            e.avisos.to_string(),
                            format!("{} não lidos", e.nao_lidos),
                        ),
                        c3(
                            "Avisos do Windows",
                            e.notificados.to_string(),
                            "avisos já notificados",
                        ),
                    ],
                );
                ui.add_space(12.0);
                ui.label(
                    RichText::new("Funcionamento")
                        .font(negrito(16.0))
                        .color(p.texto),
                );
                // grade e ultimos erros lado a lado quando ha largura
                if ui.available_width() > 900.0 {
                    ui.columns(2, |c| {
                        self.funcionamento(&mut c[0], p, &e);
                        self.erros_log(&mut c[1], p);
                    });
                } else {
                    self.funcionamento(ui, p, &e);
                    ui.add_space(6.0);
                    self.erros_log(ui, p);
                }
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
    }

    fn erros_log(&self, ui: &mut egui::Ui, p: &Paleta) {
        let Some(d) = self.banco.parent() else {
            return;
        };
        let erros = erros_do_log(d, 5);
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
                ui.add(egui::Label::new(RichText::new(l).size(12.5).color(VERMELHO)).wrap());
            }
        }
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

    #[test]
    fn cartoes_ocupam_a_largura() {
        assert_eq!(grade_cartoes(400.0).0, 2);
        assert_eq!(grade_cartoes(800.0).0, 3);
        assert_eq!(grade_cartoes(2000.0).0, 4);
        let (n, w) = grade_cartoes(1000.0);
        assert!((w + 26.0) * n as f32 + 12.0 * (n as f32 - 1.0) <= 1000.5);
    }
}
