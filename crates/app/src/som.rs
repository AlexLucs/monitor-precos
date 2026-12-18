//! Alerta sonoro junto com os avisos: beep padrao do Windows ou um arquivo de audio
//! (wav, mp3, ogg, flac) escolhido nos Ajustes.

use std::path::PathBuf;

pub const META_SOM: &str = "som_alerta";

/// O que tocar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Som {
    Desligado,
    Beep,
    Arquivo(PathBuf),
}

impl Som {
    /// Valor guardado no banco: "0", "beep" ou o caminho. Sem valor = beep (padrao).
    pub fn ler(v: Option<&str>) -> Som {
        match v.map(str::trim) {
            None | Some("") | Some("beep") => Som::Beep,
            Some("0") => Som::Desligado,
            Some(c) => Som::Arquivo(PathBuf::from(c)),
        }
    }

    pub fn gravar(&self) -> String {
        match self {
            Som::Desligado => "0".into(),
            Som::Beep => "beep".into(),
            Som::Arquivo(p) => p.display().to_string(),
        }
    }
}

static ATUAL: std::sync::Mutex<Som> = std::sync::Mutex::new(Som::Beep);

/// Som escolhido nos Ajustes (vale para os proximos avisos).
pub fn definir(s: Som) {
    if let Ok(mut a) = ATUAL.lock() {
        *a = s;
    }
}

pub fn atual() -> Som {
    ATUAL.lock().map(|a| a.clone()).unwrap_or(Som::Beep)
}

/// Extensoes aceitas no seletor de arquivo.
pub const EXTENSOES: [&str; 4] = ["wav", "mp3", "ogg", "flac"];

/// Toca sem travar quem chamou. Erro vai para o log.
pub fn tocar(s: &Som) {
    let s = s.clone();
    std::thread::spawn(move || {
        if let Err(e) = tocar_agora(&s) {
            crate::registro::erro(&format!("alerta sonoro: {e}"));
        }
    });
}

#[cfg(windows)]
fn tocar_agora(s: &Som) -> Result<(), String> {
    use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
    use windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONEXCLAMATION;
    match s {
        Som::Desligado => Ok(()),
        Som::Beep => {
            // SAFETY: chamada simples do Win32, sem ponteiros
            unsafe {
                MessageBeep(MB_ICONEXCLAMATION);
            }
            Ok(())
        }
        Som::Arquivo(p) => {
            let arq = std::fs::File::open(p).map_err(|e| format!("{}: {e}", p.display()))?;
            let saida = rodio::DeviceSinkBuilder::open_default_sink()
                .map_err(|e| format!("saída de áudio: {e}"))?;
            let tocador = rodio::play(saida.mixer(), std::io::BufReader::new(arq))
                .map_err(|e| format!("{}: {e}", p.display()))?;
            tocador.sleep_until_end();
            Ok(())
        }
    }
}

#[cfg(not(windows))]
fn tocar_agora(s: &Som) -> Result<(), String> {
    if *s != Som::Desligado {
        eprintln!("[som] {s:?}");
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_e_grava() {
        assert_eq!(Som::ler(None), Som::Beep);
        assert_eq!(Som::ler(Some("0")), Som::Desligado);
        let a = Som::ler(Some(r"C:\sons\a.mp3"));
        assert_eq!(a, Som::Arquivo(PathBuf::from(r"C:\sons\a.mp3")));
        for s in [Som::Desligado, Som::Beep, a] {
            assert_eq!(Som::ler(Some(&s.gravar())), s);
        }
    }
}
