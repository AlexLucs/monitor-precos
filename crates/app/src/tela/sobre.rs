//! Aba Sobre: versao, atualizacoes, pastas, links e linha de comando.

use eframe::egui::{self, RichText};

use super::App;
use super::pecas;
use super::tema::{AZUL, Paleta, negrito};
use crate::atualizacao::REPOSITORIO;

/// Opcoes da linha de comando mostradas na aba (opcao, o que faz).
pub const LINHA_DE_COMANDO: [(&str, &str); 7] = [
    (
        "--checar",
        "checa os preços uma vez e mostra o resultado no terminal",
    ),
    (
        "--resumo",
        "mostra, por produto, o menor e o maior preço gravados e quando mudou",
    ),
    (
        "--importar <pasta>",
        "traz os dados do sistema antigo em Python",
    ),
    ("--local <CEP>", "define a localização pelo CEP"),
    ("--banco <arquivo>", "usa outro arquivo de banco de dados"),
    ("--bandeja", "abre direto na bandeja, sem mostrar a janela"),
    ("--versao", "mostra a versão"),
];

/// Texto para colar num relato de problema.
pub fn informacoes(
    versao: &str,
    modo: &str,
    sistema: &str,
    banco: Option<u64>,
    produtos: usize,
    lojas: Option<usize>,
) -> String {
    let banco = banco
        .map(super::estatisticas::tamanho)
        .unwrap_or("—".into());
    let lojas = lojas.map(|n| n.to_string()).unwrap_or("—".into());
    format!(
        "Monitor de Preços {versao} ({modo})\nSistema: {sistema}\nBanco: {banco}\n\
         Produtos: {produtos}\nLojas: {lojas}"
    )
}

impl App {
    pub(super) fn aba_sobre(&mut self, ui: &mut egui::Ui, p: &Paleta) {
        let ctx = ui.ctx().clone();
        self.janela_atualizar(&ctx, p);
        let largura = ui.available_width();
        super::ate_a_borda(ui, 0.0, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("sobre")
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.set_max_width(largura);
                    self.faixa_versao(ui);
                    ui.add_space(6.0);
                    if largura >= 860.0 {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        ui.columns(2, |c| {
                            self.grupo_pastas(&mut c[0], p);
                            pecas::grupo(&mut c[1], p, "Atualizações", |ui| {
                                self.linhas_atualizacao(ui, p)
                            });
                            self.grupo_ajuda(&mut c[1], p);
                        });
                    } else {
                        pecas::grupo(ui, p, "Atualizações", |ui| self.linhas_atualizacao(ui, p));
                        self.grupo_pastas(ui, p);
                        self.grupo_ajuda(ui, p);
                    }
                    linha_de_comando(ui, p);
                    ui.add_space(8.0);
                });
        });
    }

    fn modo(&self) -> &'static str {
        match &self.disco.dados {
            Some(d) if d.instalado => "instalado",
            _ => "portátil",
        }
    }

    /// Faixa azul com o nome, a versao e o que o app faz.
    fn faixa_versao(&self, ui: &mut egui::Ui) {
        use egui::Color32;
        let claro = Color32::from_white_alpha(225);
        egui::Frame::new()
            .fill(AZUL)
            .corner_radius(10)
            .inner_margin(egui::Margin::symmetric(20, 16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new("Monitor de Preços")
                        .font(negrito(24.0))
                        .color(Color32::WHITE),
                );
                ui.label(
                    RichText::new(match &self.disco.dados {
                        Some(_) => format!("Versão {} ({})", env!("CARGO_PKG_VERSION"), self.modo()),
                        None => format!("Versão {}", env!("CARGO_PKG_VERSION")),
                    })
                    .font(negrito(15.0))
                    .color(Color32::WHITE),
                );
                ui.label(
                    RichText::new(
                        "Acompanha os preços do Mateus Mais nas lojas escolhidas e avisa quando mudam.",
                    )
                    .color(claro),
                );
            });
    }

    fn grupo_pastas(&mut self, ui: &mut egui::Ui, p: &Paleta) {
        let pasta = self
            .banco
            .parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_default();
        pecas::grupo(ui, p, "Pastas", |ui| {
            for (nome, caminho, nota) in [
                (
                    "Dados",
                    pasta.clone(),
                    "o banco com produtos, preços e ajustes",
                ),
                (
                    "Cópias do banco",
                    pasta.join("copias"),
                    "uma por dia (ficam as 3 mais novas) e antes de migrar ou apagar histórico",
                ),
                (
                    "Sons",
                    pasta.join(crate::som::PASTA),
                    "sons copiados para os alertas",
                ),
            ] {
                let dica = format!("{}\n{nota}", caminho.display());
                let abrir = pecas::ajuste(ui, p, nome, &dica, |ui| ui.button("Abrir").clicked());
                // pasta que ainda nao existe e criada vazia
                if abrir {
                    match std::fs::create_dir_all(&caminho) {
                        Ok(()) => crate::sistema::abrir_pasta(&caminho),
                        Err(e) => self.status = format!("não foi possível criar a pasta: {e}"),
                    }
                }
            }
            let log = pasta.join(crate::registro::ARQUIVO);
            let dica = format!(
                "{}\n{}",
                log.display(),
                if crate::registro::ligado() {
                    "ligado"
                } else {
                    "desligado (Ajustes)"
                }
            );
            let tem = self
                .disco
                .dados
                .as_ref()
                .is_some_and(|d| d.tam_log.is_some());
            let abrir = pecas::ajuste(ui, p, "Log", &dica, |ui| {
                ui.add_enabled(tem, egui::Button::new("Abrir"))
                    .on_disabled_hover_text("ligue o log em Ajustes")
                    .clicked()
            });
            if abrir {
                crate::sistema::abrir_pasta(&log);
            }
        });
    }

    fn grupo_ajuda(&mut self, ui: &mut egui::Ui, p: &Paleta) {
        pecas::grupo(ui, p, "Ajuda", |ui| {
            let repo = format!("https://github.com/{REPOSITORIO}");
            for (nome, url) in [
                ("Página do projeto", repo.clone()),
                ("Novidades das versões", format!("{repo}/releases")),
                ("Licença MIT", format!("{repo}/blob/main/LICENSE")),
            ] {
                let abrir = pecas::ajuste(ui, p, nome, "", |ui| {
                    ui.button("Abrir").on_hover_text(&url).clicked()
                });
                if abrir {
                    crate::sistema::abrir_url(&url);
                }
            }
            let dica = "versão, sistema, tamanho do banco, produtos e lojas, para colar num relato de problema";
            let copiar = pecas::ajuste(ui, p, "Informações do app", dica, |ui| {
                ui.button("Copiar").clicked()
            });
            if copiar {
                let texto = informacoes(
                    env!("CARGO_PKG_VERSION"),
                    self.modo(),
                    &format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
                    self.disco.dados.as_ref().and_then(|d| d.tam_banco),
                    self.cartoes.len(),
                    self.info.as_ref().map(|i| i.lojas),
                );
                ui.ctx().copy_text(texto);
                self.status = "informações copiadas".into();
            }
        });
    }
}

/// Opcoes da linha de comando, recolhidas: abrem ao clicar no titulo.
fn linha_de_comando(ui: &mut egui::Ui, p: &Paleta) {
    pecas::quadro(p)
        .inner_margin(egui::Margin::symmetric(16, 11))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::CollapsingHeader::new(
                RichText::new(format!(
                    "Linha de comando ({} opções)",
                    LINHA_DE_COMANDO.len()
                ))
                .font(negrito(16.0))
                .color(p.texto),
            )
            .id_salt("linha_comando_aberta")
            .default_open(false)
            .show(ui, |ui| {
                ui.label(
                    RichText::new(
                        "No PowerShell, na pasta do programa: .\\monitor-precos.exe <opção>",
                    )
                    .color(p.fraco),
                );
                ui.add_space(4.0);
                for (op, txt) in LINHA_DE_COMANDO {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(op).monospace().color(p.texto));
                        ui.label(RichText::new(txt).color(p.fraco));
                    });
                }
            });
        });
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn informacoes_para_relato() {
        let t = informacoes("0.5.0", "portátil", "windows x86_64", Some(2048), 12, None);
        assert!(t.contains("Monitor de Preços 0.5.0 (portátil)"));
        assert!(t.contains("Banco: 2 KB"));
        assert!(t.contains("Produtos: 12"));
        assert!(t.contains("Lojas: —"));
    }
}
