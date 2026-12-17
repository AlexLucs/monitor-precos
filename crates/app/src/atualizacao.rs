//! Atualizacao pelo GitHub Releases: procura a ultima versao publicada e, se for mais nova,
//! baixa o instalador (app instalado) ou o .exe portatil e troca o programa.

use std::path::Path;
use std::time::Duration;

use serde_json::Value;

pub const REPOSITORIO: &str = "AlexLucs/monitor-precos";
const LIMITE_JSON: u64 = 2 * 1024 * 1024;
const LIMITE_EXE: u64 = 80 * 1024 * 1024;
/// Chave na meta: "0" desliga a procura automatica.
pub const META_PROCURAR: &str = "procurar_atualizacoes";

#[derive(Debug, Clone, PartialEq)]
pub struct Novidade {
    pub versao: String,
    pub notas: String,
    pub pagina: String,
    pub instalador: Option<String>,
    pub portatil: Option<String>,
}

fn partes(v: &str) -> Option<(u64, u64, u64)> {
    let v = v.trim().trim_start_matches('v');
    let mut it = v.split('.').map(|p| p.parse::<u64>().ok());
    let r = (it.next()??, it.next()??, it.next()??);
    it.next().is_none().then_some(r)
}

/// `nova` e maior que `atual` (x.y.z; com ou sem "v").
pub fn mais_nova(nova: &str, atual: &str) -> bool {
    match (partes(nova), partes(atual)) {
        (Some(n), Some(a)) => n > a,
        _ => false,
    }
}

/// Le a resposta de /releases/latest. None se nao for mais nova que `atual`.
pub fn ler_release(v: &Value, atual: &str) -> Option<Novidade> {
    let tag = v.get("tag_name")?.as_str()?;
    if v.get("draft").and_then(Value::as_bool) == Some(true) || !mais_nova(tag, atual) {
        return None;
    }
    let mut instalador = None;
    let mut portatil = None;
    for a in v.get("assets")?.as_array()? {
        let (Some(nome), Some(url)) = (
            a.get("name").and_then(Value::as_str),
            a.get("browser_download_url").and_then(Value::as_str),
        ) else {
            continue;
        };
        let nome = nome.to_ascii_lowercase();
        if !nome.ends_with(".exe") || !url.starts_with("https://") {
            continue;
        }
        if nome.contains("setup") {
            instalador = Some(url.to_string());
        } else if nome.contains("portatil") {
            portatil = Some(url.to_string());
        }
    }
    Some(Novidade {
        versao: tag.trim_start_matches('v').to_string(),
        notas: v
            .get("body")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        pagina: v
            .get("html_url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        instalador,
        portatil,
    })
}

/// Procura no GitHub. Ok(None) = ja esta na ultima.
pub fn procurar() -> Result<Option<Novidade>, String> {
    let c = mateus::http::Cliente::novo("");
    let url = format!("https://api.github.com/repos/{REPOSITORIO}/releases/latest");
    let b = c.baixar(&url, LIMITE_JSON, Duration::from_secs(20))?;
    let v: Value = serde_json::from_slice(&b).map_err(|e| format!("resposta do GitHub: {e}"))?;
    Ok(ler_release(&v, env!("CARGO_PKG_VERSION")))
}

fn baixar_para(url: &str, destino: &Path) -> Result<(), String> {
    let c = mateus::http::Cliente::novo("");
    let b = c.baixar(url, LIMITE_EXE, Duration::from_secs(300))?;
    // um .exe do Windows comeca com "MZ"
    if b.len() < 1024 || !b.starts_with(b"MZ") {
        return Err("o arquivo baixado não é um programa válido".into());
    }
    std::fs::write(destino, &b).map_err(|e| format!("não consegui gravar: {e}"))
}

/// Baixa e inicia a troca. Em caso de sucesso o app precisa sair logo em seguida.
pub fn aplicar(n: &Novidade) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    if crate::banco::instalado() {
        let url = n
            .instalador
            .as_deref()
            .ok_or("a versão nova não tem instalador")?;
        let setup = std::env::temp_dir().join(format!("MonitorPrecos-Setup-{}.exe", n.versao));
        baixar_para(url, &setup)?;
        // silencioso: fecha o app, instala por cima e abre de novo (ver o .iss)
        std::process::Command::new(&setup)
            .args([
                "/SILENT",
                "/SUPPRESSMSGBOXES",
                "/NORESTART",
                "/CLOSEAPPLICATIONS",
            ])
            .spawn()
            .map_err(|e| format!("não consegui abrir o instalador: {e}"))?;
        Ok(())
    } else {
        let url = n
            .portatil
            .as_deref()
            .ok_or("a versão nova não tem .exe portátil")?;
        let novo = exe.with_extension("exe.novo");
        baixar_para(url, &novo)?;
        trocar_portatil(&exe, &novo)
    }
}

/// Espera este processo sair, troca o .exe e abre o novo.
fn trocar_portatil(exe: &Path, novo: &Path) -> Result<(), String> {
    let script = format!(
        "ping -n 3 127.0.0.1 >nul & move /Y \"{novo}\" \"{exe}\" & start \"\" \"{exe}\"",
        novo = novo.display(),
        exe = exe.display()
    );
    let mut cmd = std::process::Command::new("cmd");
    cmd.args(["/C", &script]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const SEM_JANELA: u32 = 0x0800_0000;
        cmd.creation_flags(SEM_JANELA);
    }
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("não consegui trocar o programa: {e}"))
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn compara_versoes() {
        assert!(mais_nova("v0.2.0", "0.1.0"));
        assert!(mais_nova("0.1.10", "0.1.9"));
        assert!(mais_nova("1.0.0", "0.9.9"));
        assert!(!mais_nova("v0.1.0", "0.1.0"));
        assert!(!mais_nova("0.0.9", "0.1.0"));
        assert!(!mais_nova("lixo", "0.1.0"));
        assert!(!mais_nova("0.2", "0.1.0"));
    }

    #[test]
    fn le_release_do_github() {
        let v = json!({"tag_name": "v0.2.0", "html_url": "https://github.com/x/y/releases/tag/v0.2.0",
            "body": "novidades", "draft": false, "assets": [
            {"name": "MonitorPrecos-Setup-0.2.0.exe", "browser_download_url": "https://github.com/a/setup.exe"},
            {"name": "monitor-precos-0.2.0-portatil.exe", "browser_download_url": "https://github.com/a/p.exe"},
            {"name": "outro.zip", "browser_download_url": "https://github.com/a/o.zip"}]});
        let n = ler_release(&v, "0.1.0").expect("mais nova");
        assert_eq!(n.versao, "0.2.0");
        assert_eq!(
            n.instalador.as_deref(),
            Some("https://github.com/a/setup.exe")
        );
        assert_eq!(n.portatil.as_deref(), Some("https://github.com/a/p.exe"));
        assert_eq!(ler_release(&v, "0.2.0"), None, "mesma versao");
        let mut r = v.clone();
        r["draft"] = json!(true);
        assert_eq!(ler_release(&r, "0.1.0"), None);
    }
}
