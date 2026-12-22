//! Log em disco (opcional, ligado nos Ajustes): checagens, ajustes e erros.
//! Rotativo: log.txt ate METADE bytes, depois vira log.1.txt (a anterior e apagada);
//! no total fica ate 5 MB.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const META_LOG: &str = "log_em_disco";
pub const ARQUIVO: &str = "log.txt";
const ANTERIOR: &str = "log.1.txt";
/// Cada um dos dois arquivos; juntos dao 5 MB.
pub const METADE: u64 = 5 * 1024 * 1024 / 2;

/// Pasta do log; None = desligado.
static PASTA: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Liga (com a pasta dos dados) ou desliga o log.
pub fn configurar(pasta: Option<PathBuf>) {
    if let Ok(mut p) = PASTA.lock() {
        *p = pasta;
    }
}

pub fn ligado() -> bool {
    PASTA.lock().map(|p| p.is_some()).unwrap_or(false)
}

/// Grava uma linha: "AAAA-MM-DD HH:MM:SS [tipo] texto". Falha no disco e ignorada.
pub fn gravar(tipo: &str, texto: &str) {
    let Ok(p) = PASTA.lock() else { return };
    let Some(pasta) = p.as_ref() else { return };
    let agora = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    let _ = escrever(pasta, &format!("{agora} [{tipo}] {texto}\n"), METADE);
}

/// Escreve no fim do log, girando antes se passar do limite.
pub fn escrever(pasta: &Path, linha: &str, limite: u64) -> std::io::Result<()> {
    let arq = pasta.join(ARQUIVO);
    let tam = std::fs::metadata(&arq).map(|m| m.len()).unwrap_or(0);
    if tam > 0 && tam + linha.len() as u64 > limite {
        std::fs::rename(&arq, pasta.join(ANTERIOR))?;
    }
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&arq)?
        .write_all(linha.as_bytes())
}

/// Falhas graves (panico, janela que nao abre): gravadas mesmo com o log desligado.
pub const ARQUIVO_FALHA: &str = "falha.txt";
const LIMITE_FALHA: u64 = 256 * 1024;
static PASTA_FALHA: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Todo panico, de qualquer thread, passa a ser gravado em `falha.txt` nesta pasta.
pub fn guardar_falhas(pasta: PathBuf) {
    if let Ok(mut p) = PASTA_FALHA.lock() {
        *p = Some(pasta);
    }
    let anterior = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |i| {
        falha(&format!("panico: {i}"));
        anterior(i);
    }));
}

/// Grava uma linha em `falha.txt`; devolve o arquivo, se deu para gravar.
pub fn falha(texto: &str) -> Option<PathBuf> {
    let pasta = PASTA_FALHA.lock().ok()?.clone()?;
    std::fs::create_dir_all(&pasta).ok()?;
    let arq = pasta.join(ARQUIVO_FALHA);
    // passou do limite: recomeca (so as falhas recentes interessam)
    if std::fs::metadata(&arq).is_ok_and(|m| m.len() > LIMITE_FALHA) {
        std::fs::remove_file(&arq).ok()?;
    }
    let linha = format!(
        "{} [{}] {texto}\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
        env!("CARGO_PKG_VERSION")
    );
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&arq)
        .and_then(|mut a| a.write_all(linha.as_bytes()))
        .ok()?;
    Some(arq)
}

pub fn checagem(t: &str) {
    gravar("checagem", t);
}
pub fn ajuste(chave: &str, valor: &str) {
    gravar("ajuste", &format!("{chave} = {valor}"));
}
pub fn erro(t: &str) {
    gravar("erro", t);
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn gira_ao_passar_do_limite_e_guarda_so_dois() {
        let d = std::env::temp_dir().join(format!("mp-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let l = "x".repeat(40) + "\n"; // 41 bytes
        for _ in 0..2 {
            escrever(&d, &l, 100).unwrap();
        }
        assert_eq!(std::fs::metadata(d.join(ARQUIVO)).unwrap().len(), 82);
        escrever(&d, &l, 100).unwrap(); // 123 > 100: gira
        assert_eq!(std::fs::metadata(d.join(ANTERIOR)).unwrap().len(), 82);
        assert_eq!(std::fs::metadata(d.join(ARQUIVO)).unwrap().len(), 41);
        for _ in 0..3 {
            escrever(&d, &l, 100).unwrap();
        }
        let n = std::fs::read_dir(&d).unwrap().count();
        assert_eq!(n, 2, "nunca mais de dois arquivos");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn panico_de_thread_vai_para_o_falha_txt() {
        let d = std::env::temp_dir().join(format!("mp-falha-{}", std::process::id()));
        guardar_falhas(d.clone());
        assert!(
            std::thread::spawn(|| panic!("quebrou aqui"))
                .join()
                .is_err()
        );
        let t = std::fs::read_to_string(d.join(ARQUIVO_FALHA)).unwrap();
        assert!(t.contains("quebrou aqui"), "{t}");
        let _ = std::fs::remove_dir_all(&d);
    }
}
