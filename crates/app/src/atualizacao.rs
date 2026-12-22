//! Atualizacao pelo GitHub Releases: procura a ultima versao publicada e, se for mais nova,
//! baixa o instalador (app instalado) ou o .exe portatil, confere o SHA-256 publicado na
//! mesma release (SHA256SUMS.txt) e so entao troca o programa.

use std::path::Path;
use std::time::Duration;

use serde_json::Value;
use sha2::{Digest, Sha256};

pub const REPOSITORIO: &str = "AlexLucs/monitor-precos";
const LIMITE_JSON: u64 = 2 * 1024 * 1024;
const LIMITE_SOMAS: u64 = 64 * 1024;
const LIMITE_EXE: u64 = 80 * 1024 * 1024;
const NOME_SOMAS: &str = "sha256sums.txt";
/// Chave na meta: "0" desliga a procura automatica.
pub const META_PROCURAR: &str = "procurar_atualizacoes";

/// Unico lugar de onde o app aceita baixar arquivos da atualizacao.
fn prefixo_downloads() -> String {
    format!("https://github.com/{REPOSITORIO}/releases/download/")
}

/// Arquivo publicado na release: nome (como aparece no SHA256SUMS) e endereco.
#[derive(Debug, Clone, PartialEq)]
pub struct Arquivo {
    pub nome: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Novidade {
    pub versao: String,
    pub notas: String,
    pub pagina: String,
    pub instalador: Option<Arquivo>,
    pub portatil: Option<Arquivo>,
    /// SHA256SUMS.txt da mesma release; sem ele nao ha atualizacao automatica.
    pub somas: Option<String>,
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

/// Endereco aceito: so downloads de release deste repositorio.
pub fn url_permitida(url: &str) -> bool {
    url.starts_with(&prefixo_downloads()) && !url.contains("..")
}

/// Le a resposta de /releases/latest. None se nao for mais nova que `atual`.
pub fn ler_release(v: &Value, atual: &str) -> Option<Novidade> {
    let tag = v.get("tag_name")?.as_str()?;
    if v.get("draft").and_then(Value::as_bool) == Some(true) || !mais_nova(tag, atual) {
        return None;
    }
    let mut instalador = None;
    let mut portatil = None;
    let mut somas = None;
    for a in v.get("assets")?.as_array()? {
        let (Some(nome), Some(url)) = (
            a.get("name").and_then(Value::as_str),
            a.get("browser_download_url").and_then(Value::as_str),
        ) else {
            continue;
        };
        if !url_permitida(url) {
            continue;
        }
        let minusculo = nome.to_ascii_lowercase();
        let arquivo = Arquivo {
            nome: nome.to_string(),
            url: url.to_string(),
        };
        if minusculo == NOME_SOMAS {
            somas = Some(url.to_string());
        } else if !minusculo.ends_with(".exe") {
            continue;
        } else if minusculo.contains("setup") {
            instalador = Some(arquivo);
        } else if minusculo.contains("portatil") {
            portatil = Some(arquivo);
        }
    }
    let pagina = v
        .get("html_url")
        .and_then(Value::as_str)
        .and_then(nucleo::hit::url_http)
        .unwrap_or_default();
    Some(Novidade {
        versao: tag.trim_start_matches('v').to_string(),
        notas: v
            .get("body")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        pagina,
        instalador,
        portatil,
        somas,
    })
}

/// SHA-256 (hex minusculo) do arquivo `nome` no texto do sha256sum
/// ("<hex>  <nome>" ou "<hex> *<nome>").
pub fn soma_de(texto: &str, nome: &str) -> Option<String> {
    texto.lines().find_map(|l| {
        let (hex, resto) = l.trim().split_once(char::is_whitespace)?;
        let arq = resto.trim_start().trim_start_matches('*');
        let hex = hex.to_ascii_lowercase();
        (arq == nome && hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
            .then_some(hex)
    })
}

fn sha256_hex(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

/// Procura no GitHub. Ok(None) = ja esta na ultima.
pub fn procurar() -> Result<Option<Novidade>, String> {
    let c = mateus::http::Cliente::so_https();
    let url = format!("https://api.github.com/repos/{REPOSITORIO}/releases/latest");
    let b = c.baixar(&url, LIMITE_JSON, Duration::from_secs(20))?;
    let v: Value = serde_json::from_slice(&b).map_err(|e| format!("resposta do GitHub: {e}"))?;
    Ok(ler_release(&v, env!("CARGO_PKG_VERSION")))
}

/// Confere tamanho, cabecalho de .exe e SHA-256 publicado.
pub fn conferir(b: &[u8], esperado: &str) -> Result<(), String> {
    // um .exe do Windows comeca com "MZ"
    if b.len() < 1024 || !b.starts_with(b"MZ") {
        return Err("o arquivo baixado não é um programa válido".into());
    }
    if sha256_hex(b) != esperado {
        return Err("o arquivo baixado não confere com o SHA-256 publicado".into());
    }
    Ok(())
}

fn baixar_para(n: &Novidade, arq: &Arquivo, destino: &Path) -> Result<(), String> {
    let c = mateus::http::Cliente::so_https();
    let url_somas = n
        .somas
        .as_deref()
        .ok_or("a versão nova não publicou o SHA256SUMS; atualize pela página")?;
    if !url_permitida(url_somas) || !url_permitida(&arq.url) {
        return Err("endereço de download fora do repositório oficial".into());
    }
    let somas = c.baixar(url_somas, LIMITE_SOMAS, Duration::from_secs(30))?;
    let esperado = soma_de(&String::from_utf8_lossy(&somas), &arq.nome)
        .ok_or("o SHA256SUMS não traz este arquivo")?;
    let b = c.baixar(&arq.url, LIMITE_EXE, Duration::from_secs(300))?;
    conferir(&b, &esperado)?;
    std::fs::write(destino, &b).map_err(|e| format!("não consegui gravar: {e}"))
}

/// Comeco do nome do instalador baixado para a pasta temporaria.
const PREFIXO_SETUP: &str = "MonitorPrecos-Setup-";

/// Apaga da pasta dada os instaladores de atualizacoes anteriores. Um que ainda esteja
/// aberto nao sai agora: fica para a proxima vez.
pub fn limpar_instaladores(pasta: &Path) {
    for e in std::fs::read_dir(pasta).into_iter().flatten().flatten() {
        let nome = e.file_name().to_string_lossy().to_string();
        if nome.starts_with(PREFIXO_SETUP) && nome.ends_with(".exe") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Baixa e inicia a troca. Em caso de sucesso o app precisa sair logo em seguida.
pub fn aplicar(n: &Novidade) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    if crate::banco::instalado() {
        let arq = n
            .instalador
            .as_ref()
            .ok_or("a versão nova não tem instalador")?;
        let setup = std::env::temp_dir().join(format!("{PREFIXO_SETUP}{}.exe", n.versao));
        baixar_para(n, arq, &setup)?;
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
        let arq = n
            .portatil
            .as_ref()
            .ok_or("a versão nova não tem .exe portátil")?;
        let novo = exe.with_extension("exe.novo");
        baixar_para(n, arq, &novo)?;
        trocar_portatil(&exe, &novo)
    }
}

/// Script que espera este processo sair (ate 30 tentativas de 1 s), troca o .exe e abre o
/// novo. Se nao conseguir trocar, nao reabre nada e deixa o motivo no log da pasta.
/// Os caminhos chegam pelas variaveis MP_NOVO, MP_EXE e MP_LOG: o cmd le o arquivo na
/// pagina de codigo antiga, e um acento escrito aqui viraria outro caractere.
pub fn script_troca(pid: u32) -> String {
    format!(
        "@echo off\r\n\
         set /a n=0\r\n\
         :espera\r\n\
         tasklist /FI \"PID eq {pid}\" | find \"{pid}\" >nul\r\n\
         if not errorlevel 1 (\r\n\
           set /a n+=1\r\n\
           if %n% GEQ 30 goto falhou\r\n\
           ping -n 2 127.0.0.1 >nul\r\n\
           goto espera\r\n\
         )\r\n\
         set /a t=0\r\n\
         :troca\r\n\
         move /Y \"%MP_NOVO%\" \"%MP_EXE%\" >nul 2>&1 && goto abre\r\n\
         set /a t+=1\r\n\
         if %t% GEQ 10 goto falhou\r\n\
         ping -n 2 127.0.0.1 >nul\r\n\
         goto troca\r\n\
         :abre\r\n\
         start \"\" \"%MP_EXE%\"\r\n\
         goto fim\r\n\
         :falhou\r\n\
         echo nao consegui trocar o programa; a versao nova ficou em \"%MP_NOVO%\" > \"%MP_LOG%\"\r\n\
         :fim\r\n\
         del \"%~f0\"\r\n"
    )
}

/// Espera este processo sair, troca o .exe e abre o novo.
fn trocar_portatil(exe: &Path, novo: &Path) -> Result<(), String> {
    let script =
        std::env::temp_dir().join(format!("monitor-precos-troca-{}.cmd", std::process::id()));
    std::fs::write(&script, script_troca(std::process::id()))
        .map_err(|e| format!("não consegui preparar a troca: {e}"))?;
    let mut cmd = std::process::Command::new("cmd");
    cmd.arg("/C")
        .arg(&script)
        .env("MP_NOVO", novo)
        .env("MP_EXE", exe)
        .env("MP_LOG", exe.with_extension("atualizacao.txt"));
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

    fn url(n: &str) -> String {
        format!("https://github.com/{REPOSITORIO}/releases/download/v0.2.0/{n}")
    }

    #[test]
    fn le_release_do_github() {
        let v = json!({"tag_name": "v0.2.0", "html_url": "https://github.com/x/y/releases/tag/v0.2.0",
            "body": "novidades", "draft": false, "assets": [
            {"name": "MonitorPrecos-Setup-0.2.0.exe", "browser_download_url": url("MonitorPrecos-Setup-0.2.0.exe")},
            {"name": "monitor-precos-0.2.0-portatil.exe", "browser_download_url": url("monitor-precos-0.2.0-portatil.exe")},
            {"name": "SHA256SUMS.txt", "browser_download_url": url("SHA256SUMS.txt")},
            {"name": "outro.zip", "browser_download_url": url("outro.zip")}]});
        let n = ler_release(&v, "0.1.0").expect("mais nova");
        assert_eq!(n.versao, "0.2.0");
        assert_eq!(
            n.instalador.as_ref().map(|a| a.nome.as_str()),
            Some("MonitorPrecos-Setup-0.2.0.exe")
        );
        assert_eq!(
            n.portatil.as_ref().map(|a| a.url.clone()),
            Some(url("monitor-precos-0.2.0-portatil.exe"))
        );
        assert_eq!(n.somas, Some(url("SHA256SUMS.txt")));
        assert_eq!(ler_release(&v, "0.2.0"), None, "mesma versao");
        let mut r = v.clone();
        r["draft"] = json!(true);
        assert_eq!(ler_release(&r, "0.1.0"), None);
    }

    #[test]
    fn recusa_download_de_outro_lugar() {
        let v = json!({"tag_name": "v0.2.0", "html_url": "javascript:alert(1)", "assets": [
            {"name": "x-setup.exe", "browser_download_url": "https://exemplo.com/x-setup.exe"},
            {"name": "x-portatil.exe", "browser_download_url": "https://github.com/outro/repo/releases/download/v1/x-portatil.exe"}]});
        let n = ler_release(&v, "0.1.0").expect("mais nova");
        assert_eq!(n.instalador, None);
        assert_eq!(n.portatil, None);
        assert_eq!(n.pagina, "", "pagina que nao e http(s) fica vazia");
        assert!(!url_permitida(&url("../../x.exe")));
    }

    #[test]
    fn le_somas_do_sha256sum() {
        let h = "a".repeat(64);
        let t = format!(
            "{h}  MonitorPrecos-Setup-0.2.0.exe\n{}  *p.exe\n",
            "B".repeat(64)
        );
        assert_eq!(soma_de(&t, "MonitorPrecos-Setup-0.2.0.exe"), Some(h));
        assert_eq!(soma_de(&t, "p.exe"), Some("b".repeat(64)));
        assert_eq!(soma_de(&t, "outro.exe"), None);
        assert_eq!(soma_de("curto  p.exe", "p.exe"), None);
    }

    #[test]
    fn confere_hash_e_cabecalho() {
        let mut b = b"MZ".to_vec();
        b.resize(2048, 7);
        let certo = sha256_hex(&b);
        assert!(conferir(&b, &certo).is_ok());
        assert!(conferir(&b, &"0".repeat(64)).is_err());
        assert!(conferir(b"MZ", &certo).is_err());
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn script_de_troca_espera_e_nao_reabre_se_falhar() {
        let s = script_troca(42);
        assert!(s.is_ascii(), "o cmd nao le UTF-8");
        assert!(s.contains("PID eq 42"));
        assert!(s.contains("goto falhou"));
        assert!(s.find("move /Y").unwrap_or(0) < s.find("start").unwrap_or(0));
    }

    #[test]
    fn limpa_so_os_instaladores_do_app() {
        let d = std::env::temp_dir().join(format!("mp-setup-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for n in [
            "MonitorPrecos-Setup-0.5.2.exe",
            "outro-Setup.exe",
            "nota.txt",
        ] {
            std::fs::write(d.join(n), b"x").unwrap();
        }
        limpar_instaladores(&d);
        assert!(!d.join("MonitorPrecos-Setup-0.5.2.exe").exists());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 2);
        let _ = std::fs::remove_dir_all(&d);
    }
}
