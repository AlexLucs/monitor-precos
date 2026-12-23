//! Aba Sobre: versao, atualizacoes, pastas, links e linha de comando.

use eframe::egui::{self, RichText};

use super::App;
use super::tema::{Paleta, negrito};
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
        egui::ScrollArea::vertical()
            .id_salt("sobre")
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("Monitor de Preços")
                        .font(negrito(20.0))
                        .color(p.texto),
                );
                ui.label(
                    RichText::new(
                        "Acompanha os preços do Mateus Mais nas lojas escolhidas e avisa quando mudam.",
                    )
                    .color(p.fraco),
                );
                ui.add_space(12.0);
                self.sobre(ui, p);

                ui.add_space(16.0);
                ui.label(RichText::new("Pastas").font(negrito(16.0)).color(p.texto));
                ui.add_space(4.0);
                let pasta = self
                    .banco
                    .parent()
                    .map(std::path::Path::to_path_buf)
                    .unwrap_or_default();
                egui::Grid::new("pastas")
                    .num_columns(3)
                    .spacing([12.0, 6.0])
                    .show(ui, |ui| {
                        for (nome, caminho, nota) in [
                            ("Cópias do banco", pasta.join("copias"), "uma por dia (ficam as 3 mais novas) e antes de migrar ou apagar histórico"),
                            ("Sons", pasta.join(crate::som::PASTA), "sons copiados para os alertas"),
                        ] {
                            ui.label(nome);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(caminho.display().to_string()).color(p.fraco));
                                // pasta que ainda nao existe e criada vazia
                                if ui.button("Abrir").clicked() {
                                    match std::fs::create_dir_all(&caminho) {
                                        Ok(()) => crate::sistema::abrir_pasta(&caminho),
                                        Err(e) => {
                                            self.status =
                                                format!("não foi possível criar a pasta: {e}")
                                        }
                                    }
                                }
                            });
                            ui.label(RichText::new(nota).color(p.fraco));
                            ui.end_row();
                        }
                        let log = pasta.join(crate::registro::ARQUIVO);
                        ui.label("Log");
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(log.display().to_string()).color(p.fraco));
                            if ui
                                .add_enabled(
                                    self.disco.dados.as_ref().is_some_and(|d| d.tam_log.is_some()),
 egui::Button::new("Abrir"))
                                .on_disabled_hover_text("ligue o log em Ajustes")
                                .clicked()
                            {
                                crate::sistema::abrir_pasta(&log);
                            }
                        });
                        ui.label(
                            RichText::new(if crate::registro::ligado() {
                                "ligado"
                            } else {
                                "desligado (Ajustes)"
                            })
                            .color(p.fraco),
                        );
                        ui.end_row();
                    });

                ui.add_space(16.0);
                ui.label(RichText::new("Ajuda").font(negrito(16.0)).color(p.texto));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let repo = format!("https://github.com/{REPOSITORIO}");
                    if ui.link("Página do projeto").on_hover_text(&repo).clicked() {
                        crate::sistema::abrir_url(&repo);
                    }
                    ui.label("·");
                    let notas = format!("{repo}/releases");
                    if ui.link("Novidades das versões").on_hover_text(&notas).clicked() {
                        crate::sistema::abrir_url(&notas);
                    }
                    ui.label("·");
                    let lic = format!("{repo}/blob/main/LICENSE");
                    if ui.link("Licença MIT").on_hover_text(&lic).clicked() {
                        crate::sistema::abrir_url(&lic);
                    }
                    ui.label("·");
                    if ui
                        .button("Copiar informações")
                        .on_hover_text("versão, sistema, tamanho do banco, produtos e lojas, para colar num relato de problema")
                        .clicked()
                    {
                        let texto = informacoes(
                            env!("CARGO_PKG_VERSION"),
                            if self.disco.dados.as_ref().is_some_and(|d| d.instalado) {
                                "instalado"
                            } else {
                                "portátil"
                            },
                            &format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
                            self.disco.dados.as_ref().and_then(|d| d.tam_banco),
                            self.cartoes.len(),
                            self.info.as_ref().map(|i| i.lojas),
                        );
                        ui.ctx().copy_text(texto);
                        self.status = "informações copiadas".into();
                    }
                });

                ui.add_space(16.0);
                // recolhida: abre ao clicar no titulo
                egui::CollapsingHeader::new(
                    RichText::new(format!("Linha de comando ({} opções)", LINHA_DE_COMANDO.len()))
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
                    egui::Grid::new("linha_comando")
                        .num_columns(2)
                        .spacing([24.0, 4.0])
                        .show(ui, |ui| {
                            for (op, txt) in LINHA_DE_COMANDO {
                                ui.label(RichText::new(op).monospace().color(p.texto));
                                ui.label(RichText::new(txt).color(p.fraco));
                                ui.end_row();
                            }
                        });
                });
            });
    }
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
