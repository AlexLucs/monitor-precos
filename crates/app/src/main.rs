//! monitor-precos: abre a janela do app (sem argumentos ou com --bandeja) ou roda um comando
//! no terminal (--checar, --importar, --resumo).

// Sem janela de terminal no Windows; a linha de comando se liga ao terminal de quem chamou.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::path::PathBuf;
use std::process::ExitCode;

use app::banco::{importar_pasta, resumo};
use app::checar::{Opcoes, checar, em_json, em_texto};

const AJUDA: &str = "Uso:
  monitor-precos [--banco <arquivo.db>] [--bandeja] abre a janela (--bandeja: só o ícone)
  monitor-precos --importar <pasta do script Python> [--banco <arquivo.db>]
  monitor-precos --checar [--banco <arquivo.db>] [--local <CEP>] [--arquivo <respostas.json>] [--json]
  monitor-precos --resumo [--banco <arquivo.db>]
  monitor-precos --versao
  monitor-precos --checar --config <_config.json> [--estado <_estado.json>] [--local ..] [--arquivo ..] [--json]

  --importar  copia lojas, produtos, estado e histórico do mateusmais_to_rss para o banco (uma vez só)
  --checar    consulta os preços, mostra o resultado e grava no banco
  --resumo    dias, checagens, menor e maior preço de cada produto no banco
  --versao    mostra a versão
  --banco     arquivo do banco (padrão: %LOCALAPPDATA%\\Monitor de Preços\\monitor-precos.db;
              no portátil, a pasta dados ao lado do .exe)
  --local     CEP (ex.: 01001000) ou arquivo local.json; com banco, fica guardado nele (basta uma vez)
  --arquivo   respostas gravadas (--salvar do Python, HAR ou busca) em vez da rede
  --json      saída em JSON
  --config    modo só leitura com os arquivos do Python (nada é gravado)
  --estado    estado do Python, para o modo --config";

#[derive(Debug, PartialEq)]
enum Comando {
    Checar(Opcoes),
    Importar(PathBuf, Option<PathBuf>),
    Resumo(Option<PathBuf>),
    Janela(Option<PathBuf>, bool),
}

/// Valor da opcao em args[*i]; avanca i.
fn caminho(args: &[String], i: &mut usize) -> Result<PathBuf, String> {
    let v = args
        .get(*i + 1)
        .map(PathBuf::from)
        .ok_or(format!("{} precisa de um caminho", args[*i]))?;
    *i += 1;
    Ok(v)
}

fn ler_args(args: &[String]) -> Result<Comando, String> {
    let mut op = Opcoes::default();
    let mut checar = false;
    let mut importar = None;
    let mut resumo = false;
    let mut bandeja = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--checar" => checar = true,
            "--resumo" => resumo = true,
            "--json" => op.json = true,
            "--importar" => importar = Some(caminho(args, &mut i)?),
            "--banco" => op.banco = Some(caminho(args, &mut i)?),
            "--config" => op.config = Some(caminho(args, &mut i)?),
            "--estado" => op.estado = Some(caminho(args, &mut i)?),
            "--local" => op.local = Some(caminho(args, &mut i)?),
            "--arquivo" => op.arquivo = Some(caminho(args, &mut i)?),
            "--bandeja" => bandeja = true,
            "-h" | "--help" | "/?" => return Err(String::new()),
            outro => return Err(format!("opção desconhecida: {outro}")),
        }
        i += 1;
    }
    match (checar, importar, resumo) {
        (true, None, false) => {
            if op.config.is_some() && op.banco.is_some() {
                return Err("use --config (só leitura) ou --banco, não os dois".into());
            }
            if op.config.is_none() && op.estado.is_some() {
                return Err("--estado só vale com --config".into());
            }
            Ok(Comando::Checar(op))
        }
        (false, Some(p), false) => Ok(Comando::Importar(p, op.banco)),
        (false, None, true) => Ok(Comando::Resumo(op.banco)),
        (false, None, false)
            if args.iter().all(|a| {
                a == "--banco"
                    || a == "--bandeja"
                    || Some(a.as_str()) == op.banco.as_ref().and_then(|b| b.to_str())
            }) =>
        {
            Ok(Comando::Janela(op.banco, bandeja))
        }
        (false, None, false) => Err(String::new()),
        _ => Err("escolha um só: --checar, --importar ou --resumo".into()),
    }
}

/// No Windows o .exe nao tem console proprio: com argumentos de linha de comando, usa o
/// terminal (PowerShell) de onde foi chamado para mostrar a saida.
#[cfg(windows)]
fn ligar_terminal(args: &[String]) {
    let so_janela = args
        .iter()
        .all(|a| a == "--bandeja" || a == "--banco" || !a.starts_with("--"));
    if !so_janela {
        // SAFETY: chamada simples da API do Windows, sem ponteiros
        unsafe {
            windows_sys::Win32::System::Console::AttachConsole(
                windows_sys::Win32::System::Console::ATTACH_PARENT_PROCESS,
            );
        }
    }
}

#[cfg(not(windows))]
fn ligar_terminal(_: &[String]) {}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    ligar_terminal(&args);
    // usado pelo workflow de versoes para o icone do instalador
    if let [a, arq] = args.as_slice()
        && a == "--gravar-icone"
    {
        return match std::fs::write(arq, app::icone::ico(&[16, 24, 32, 48, 64, 256])) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("erro: {e}");
                ExitCode::from(1)
            }
        };
    }
    if args.iter().any(|a| a == "--versao") {
        println!("monitor-precos {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    let cmd = match ler_args(&args) {
        Ok(c) => c,
        Err(e) => {
            if !e.is_empty() {
                eprintln!("erro: {e}\n");
            }
            eprintln!("{AJUDA}");
            return ExitCode::from(2);
        }
    };
    let saida = match cmd {
        Comando::Janela(banco, bandeja) => {
            // ja aberto: a outra instancia aparece e esta sai
            let app::sistema::Instancia::Primeira(unica) = app::sistema::instancia_unica() else {
                return ExitCode::SUCCESS;
            };
            app::sistema::definir_identidade();
            let banco = banco.unwrap_or_else(app::banco::caminho_padrao);
            app::registro::guardar_falhas(
                banco
                    .parent()
                    .map(std::path::Path::to_path_buf)
                    .unwrap_or_default(),
            );
            return match app::tela::abrir(banco, bandeja, unica) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    // sem terminal: a mensagem precisa aparecer em algum lugar
                    let arq = app::registro::falha(&format!("janela: {e}"));
                    app::sistema::mensagem(
                        "O Monitor de Preços não abriu",
                        &match arq {
                            Some(a) => format!("{e}\n\nDetalhes em {}", a.display()),
                            None => e.to_string(),
                        },
                    );
                    ExitCode::from(1)
                }
            };
        }
        Comando::Importar(pasta, banco) => importar_pasta(&pasta, &banco).map(|t| (t, false)),
        Comando::Resumo(banco) => resumo(&banco).map(|t| (t, false)),
        Comando::Checar(op) => checar(&op).map(|mut r| {
            if op.config.is_none() && app::sistema::app_aberto() {
                r.avisos.push(
                    "o app está aberto e também checa: feche-o para os dois não gravarem ao mesmo tempo"
                        .into(),
                );
            }
            let falhou = r.etapas.pedidos > 0 && r.etapas.erros >= r.etapas.pedidos;
            let t = if op.json {
                serde_json::to_string_pretty(&em_json(&r)).unwrap_or_default()
            } else {
                em_texto(&r)
            };
            (t, falhou)
        }),
    };
    match saida {
        Ok((t, falhou)) => {
            println!("{t}");
            if falhou {
                ExitCode::from(1)
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(e) => {
            eprintln!("erro: {e}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn a(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn argumentos() {
        let Comando::Checar(op) = ler_args(&a(&[
            "--checar", "--config", "c.json", "--estado", "e.json", "--json",
        ]))
        .unwrap() else {
            panic!("esperava checar")
        };
        assert_eq!(op.config, Some(PathBuf::from("c.json")));
        assert_eq!(op.estado, Some(PathBuf::from("e.json")));
        assert!(op.json);
        let Comando::Checar(op) = ler_args(&a(&["--checar"])).unwrap() else {
            panic!("esperava checar")
        };
        assert_eq!((op.config, op.banco), (None, None));
        assert_eq!(
            ler_args(&a(&["--importar", "py", "--banco", "b.db"])).unwrap(),
            Comando::Importar(PathBuf::from("py"), Some(PathBuf::from("b.db")))
        );
        assert_eq!(ler_args(&a(&["--resumo"])).unwrap(), Comando::Resumo(None));
        assert_eq!(ler_args(&a(&[])).unwrap(), Comando::Janela(None, false));
        assert_eq!(
            ler_args(&a(&["--bandeja"])).unwrap(),
            Comando::Janela(None, true)
        );
        assert_eq!(
            ler_args(&a(&["--banco", "b.db"])).unwrap(),
            Comando::Janela(Some(PathBuf::from("b.db")), false)
        );
        assert!(ler_args(&a(&["--json"])).is_err());
        assert!(ler_args(&a(&["--config", "c"])).is_err());
        assert!(
            ler_args(&a(&["--checar", "--resumo"]))
                .unwrap_err()
                .contains("um só")
        );
        assert!(
            ler_args(&a(&["--checar", "--estado", "e"]))
                .unwrap_err()
                .contains("--config")
        );
        assert!(
            ler_args(&a(&["--checar", "--config", "c", "--banco", "b"]))
                .unwrap_err()
                .contains("não os dois")
        );
        assert!(
            ler_args(&a(&["--checar", "--config"]))
                .unwrap_err()
                .contains("caminho")
        );
        assert!(
            ler_args(&a(&["--checar", "--xyz"]))
                .unwrap_err()
                .contains("desconhecida")
        );
    }
}
