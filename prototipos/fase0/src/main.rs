//! Monitor de Precos, fase 0: prova descartavel de viabilidade no Windows.
//! Janela egui, bandeja, aviso clicavel, grafico e inicio com o Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]
// Fora do Windows so a logica e testada; a parte do sistema fica sem uso.
#![cfg_attr(not(windows), allow(dead_code))]

mod ajustes;
mod app;
mod grafico;
mod icone;
mod motor;
mod plataforma;
mod sinal;

use eframe::egui;

fn main() -> eframe::Result {
    motor::inicio();

    if let plataforma::Instancia::JaExiste = plataforma::instancia_unica() {
        // A outra copia foi avisada e vai mostrar a janela.
        return Ok(());
    }

    let comecar_escondida = std::env::args().any(|a| a == plataforma::ARG_BANDEJA);
    let caminho = ajustes::pasta_do_exe().join("fase0_ajustes.txt");
    let (aj, existia) = ajustes::Ajustes::carregar(&caminho);

    // Primeira execucao: grava os ajustes padrao e aplica o inicio com o Windows (ligado por padrao).
    if !existia {
        let _ = aj.salvar(&caminho);
        motor::registrar("Primeira execução: ajustes padrão gravados");
        if aj.iniciar_com_windows
            && let Err(e) = plataforma::definir_inicio_windows(true)
        {
            motor::registrar(&format!("Início com o Windows: {e}"));
        }
    }
    if let Err(e) = icone::gravar_png() {
        motor::registrar(&format!("Ícone PNG: {e}"));
    }
    match plataforma::registrar_id_app() {
        Ok(()) => motor::registrar("Identificador dos avisos registrado em HKCU"),
        Err(e) => motor::registrar(&format!("Identificador dos avisos: {e}")),
    }
    if comecar_escondida {
        motor::registrar("Iniciado escondido na bandeja (--bandeja)");
    }

    motor::com_estado(|e| {
        e.ligado = aj.motor_ligado;
        e.intervalo_s = aj.intervalo_motor_s;
        e.avisar = aj.avisar_no_motor;
        e.id_proprio = aj.id_proprio;
    });
    motor::iniciar();

    let (rgba, lado) = icone::rgba(64);
    let opcoes = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(plataforma::NOME_APP)
            .with_inner_size([900.0, 600.0])
            .with_min_inner_size([600.0, 400.0])
            .with_visible(!comecar_escondida)
            .with_icon(egui::IconData {
                rgba,
                width: lado,
                height: lado,
            }),
        ..Default::default()
    };

    eframe::run_native(
        plataforma::NOME_APP,
        opcoes,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, aj, caminho, comecar_escondida)))),
    )
}
