//! Alerta sonoro junto com os avisos: beep padrao do Windows ou um arquivo de audio
//! (wav, mp3, ogg, flac) escolhido nos Ajustes.

use std::path::{Path, PathBuf};

pub const META_SOM: &str = "som_alerta";
/// Volume do alerta, 0 a 100 (padrao 100).
pub const META_VOLUME: &str = "som_volume";
/// Pasta (dentro da pasta dos dados) com as copias dos sons escolhidos.
pub const PASTA: &str = "sons";
/// Tamanho maximo do nome dado a um som.
const NOME_MAX: usize = 60;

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

static VOLUME: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(100);

/// Volume de 0 a 100 (vale para os proximos toques).
pub fn definir_volume(v: u8) {
    VOLUME.store(v.min(100), std::sync::atomic::Ordering::Relaxed);
}

pub fn volume() -> u8 {
    VOLUME.load(std::sync::atomic::Ordering::Relaxed)
}

/// Le o volume gravado; sem valor ou invalido = 100.
pub fn ler_volume(v: Option<&str>) -> u8 {
    v.and_then(|t| t.trim().parse::<u8>().ok())
        .map(|n| n.min(100))
        .unwrap_or(100)
}

/// Confere o nome dado pelo usuario e devolve como fica no arquivo.
pub fn nome_valido(nome: &str) -> Result<String, String> {
    let limpo: String = nome
        .chars()
        .filter(|c| {
            !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') && !c.is_control()
        })
        .collect();
    let limpo = limpo.trim().trim_end_matches('.').trim().to_string();
    if limpo.is_empty() {
        return Err("Dê um nome ao som.".into());
    }
    if limpo.chars().count() > NOME_MAX {
        return Err(format!("Use no máximo {NOME_MAX} letras."));
    }
    Ok(limpo)
}

fn extensao_aceita(p: &Path) -> Option<String> {
    let e = p.extension()?.to_string_lossy().to_lowercase();
    EXTENSOES.contains(&e.as_str()).then_some(e)
}

/// Sons guardados na pasta, por nome: (nome, arquivo).
pub fn listar(pasta: &Path) -> Vec<(String, PathBuf)> {
    let Ok(ler) = std::fs::read_dir(pasta) else {
        return Vec::new();
    };
    let mut v: Vec<(String, PathBuf)> = ler
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file() && extensao_aceita(p).is_some())
        .filter_map(|p| Some((p.file_stem()?.to_string_lossy().to_string(), p)))
        .collect();
    v.sort_by_key(|(n, _)| n.to_lowercase());
    v
}

/// Copia `origem` para a pasta com o nome dado. Nao sobrescreve um som que ja existe.
pub fn copiar(pasta: &Path, origem: &Path, nome: &str) -> Result<PathBuf, String> {
    let nome = nome_valido(nome)?;
    let ext = extensao_aceita(origem)
        .ok_or_else(|| format!("Formato não aceito (use {}).", EXTENSOES.join(", ")))?;
    if listar(pasta)
        .iter()
        .any(|(n, _)| n.to_lowercase() == nome.to_lowercase())
    {
        return Err(format!("Já existe um som chamado \"{nome}\"."));
    }
    std::fs::create_dir_all(pasta).map_err(|e| format!("{}: {e}", pasta.display()))?;
    let destino = pasta.join(format!("{nome}.{ext}"));
    std::fs::copy(origem, &destino).map_err(|e| format!("{}: {e}", origem.display()))?;
    Ok(destino)
}

/// Apaga a copia. So apaga arquivo de dentro da pasta dos sons.
pub fn remover(pasta: &Path, arquivo: &Path) -> Result<(), String> {
    let dentro = arquivo
        .parent()
        .zip(pasta.canonicalize().ok())
        .and_then(|(p, base)| p.canonicalize().ok().map(|p| p == base))
        .unwrap_or(false);
    if !dentro {
        return Err("Esse arquivo não está na pasta dos sons.".into());
    }
    std::fs::remove_file(arquivo).map_err(|e| format!("{}: {e}", arquivo.display()))
}

/// Som antigo (arquivo fora da pasta): copia para a pasta com o nome do arquivo.
/// Devolve o novo som se copiou; o original nao e tocado.
pub fn trazer_para_pasta(pasta: &Path, s: &Som) -> Option<Som> {
    let Som::Arquivo(p) = s else {
        return None;
    };
    if p.parent().is_some_and(|d| d == pasta) || !p.is_file() {
        return None;
    }
    let nome = p.file_stem()?.to_string_lossy().to_string();
    // ja copiado antes (mesmo nome): usa a copia
    if let Some((_, a)) = listar(pasta).into_iter().find(|(n, a)| {
        n.to_lowercase() == nome.to_lowercase() && extensao_aceita(a) == extensao_aceita(p)
    }) {
        return Some(Som::Arquivo(a));
    }
    copiar(pasta, p, &nome).ok().map(Som::Arquivo)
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

/// Sons de alerta que vem com o Windows (o primeiro que existir).
#[cfg_attr(not(windows), allow(dead_code))]
const SONS_WINDOWS: [&str; 3] = [
    "Windows Exclamation.wav",
    "Windows Notify System Generic.wav",
    "Windows Background.wav",
];

#[cfg(windows)]
fn tocar_arquivo(p: &std::path::Path) -> Result<(), String> {
    let arq = std::fs::File::open(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let saida = rodio::DeviceSinkBuilder::open_default_sink()
        .map_err(|e| format!("saída de áudio: {e}"))?;
    let som = rodio::Decoder::try_from(arq).map_err(|e| format!("{}: {e}", p.display()))?;
    // o volume entra antes do som: rodio::play comecaria no maximo
    let tocador = rodio::Player::connect_new(saida.mixer());
    tocador.set_volume(volume() as f32 / 100.0);
    tocador.append(som);
    tocador.sleep_until_end();
    Ok(())
}

#[cfg(windows)]
fn tocar_agora(s: &Som) -> Result<(), String> {
    match s {
        Som::Desligado => Ok(()),
        Som::Beep => {
            // o MessageBeep fica mudo quando o esquema de sons do Windows nao tem o
            // "Exclamacao"; o arquivo de C:\Windows\Media toca sempre
            let pasta = std::env::var_os("WINDIR")
                .map(|w| std::path::PathBuf::from(w).join("Media"))
                .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows\Media"));
            if let Some(a) = SONS_WINDOWS
                .iter()
                .map(|n| pasta.join(n))
                .find(|a| a.exists())
                && tocar_arquivo(&a).is_ok()
            {
                return Ok(());
            }
            use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
            use windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONEXCLAMATION;
            // SAFETY: chamada simples do Win32, sem ponteiros
            unsafe {
                MessageBeep(MB_ICONEXCLAMATION);
            }
            Ok(())
        }
        Som::Arquivo(p) => tocar_arquivo(p),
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

    #[test]
    fn volume_gravado() {
        assert_eq!(ler_volume(None), 100);
        assert_eq!(ler_volume(Some("40")), 40);
        assert_eq!(ler_volume(Some("250")), 100);
        assert_eq!(ler_volume(Some("x")), 100);
    }

    #[test]
    fn nomes_de_som() {
        assert_eq!(nome_valido("  Sino  ").unwrap(), "Sino");
        assert_eq!(nome_valido("a/b:c?").unwrap(), "abc");
        assert!(nome_valido(" ... ").is_err());
        assert!(nome_valido(&"x".repeat(61)).is_err());
    }

    #[test]
    fn copia_lista_e_remove() {
        let base = std::env::temp_dir().join(format!("mp-sons-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let pasta = base.join(PASTA);
        std::fs::create_dir_all(&base).unwrap();
        let orig = base.join("original.WAV");
        std::fs::write(&orig, b"RIFF").unwrap();
        let c = copiar(&pasta, &orig, "Sino").unwrap();
        assert_eq!(c, pasta.join("Sino.wav"));
        assert!(copiar(&pasta, &orig, "sino").is_err(), "nome repetido");
        assert!(copiar(&pasta, &base.join("x.txt"), "Outro").is_err());
        assert_eq!(listar(&pasta), vec![("Sino".to_string(), c.clone())]);
        // som antigo fora da pasta vira copia com o nome do arquivo
        let s = trazer_para_pasta(&pasta, &Som::Arquivo(orig.clone())).unwrap();
        assert_eq!(s, Som::Arquivo(pasta.join("original.wav")));
        assert_eq!(trazer_para_pasta(&pasta, &s), None, "ja esta na pasta");
        assert!(remover(&pasta, &orig).is_err(), "fora da pasta nao apaga");
        assert!(orig.exists());
        remover(&pasta, &c).unwrap();
        assert!(!c.exists());
        let _ = std::fs::remove_dir_all(&base);
    }
}
