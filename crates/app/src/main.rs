//! monitor-precos: fase 1, so o comando --checar.

use std::path::PathBuf;
use std::process::ExitCode;

use app::checar::{Opcoes, checar, em_json, em_texto};

const AJUDA: &str =
    "Uso: monitor-precos --checar --config <_config.json> [--estado <_estado.json>] \
[--local <local.json>] [--arquivo <respostas.json>] [--json]

  --config   configuração do mateusmais_to_rss (só leitura)
  --estado   estado do mateusmais_to_rss, para saber o último preço avisado (só leitura)
  --local    {\"latitude\": .., \"longitude\": .., \"codigo_ibge\": \"..\"} para ler as lojas da API
  --arquivo  respostas gravadas (--salvar do Python, HAR ou busca) em vez da rede
  --json     saída em JSON

Nada é gravado em disco.";

fn ler_args(args: &[String]) -> Result<Opcoes, String> {
    let mut op = Opcoes::default();
    let mut checar = false;
    let mut config = None;
    let mut i = 0;
    while i < args.len() {
        let valor = |i: usize| {
            args.get(i + 1)
                .map(PathBuf::from)
                .ok_or(format!("{} precisa de um caminho", args[i]))
        };
        match args[i].as_str() {
            "--checar" => checar = true,
            "--json" => op.json = true,
            "--config" => {
                config = Some(valor(i)?);
                i += 1;
            }
            "--estado" => {
                op.estado = Some(valor(i)?);
                i += 1;
            }
            "--local" => {
                op.local = Some(valor(i)?);
                i += 1;
            }
            "--arquivo" => {
                op.arquivo = Some(valor(i)?);
                i += 1;
            }
            "-h" | "--help" | "/?" => return Err(String::new()),
            outro => return Err(format!("opção desconhecida: {outro}")),
        }
        i += 1;
    }
    if !checar {
        return Err(String::new());
    }
    op.config = config.ok_or("--config é obrigatório")?;
    Ok(op)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let op = match ler_args(&args) {
        Ok(op) => op,
        Err(e) => {
            if !e.is_empty() {
                eprintln!("erro: {e}\n");
            }
            eprintln!("{AJUDA}");
            return ExitCode::from(2);
        }
    };
    match checar(&op) {
        Ok(r) => {
            if op.json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&em_json(&r)).unwrap_or_default()
                );
            } else {
                println!("{}", em_texto(&r));
            }
            if r.etapas.pedidos > 0 && r.etapas.erros >= r.etapas.pedidos {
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
        let op = ler_args(&a(&[
            "--checar", "--config", "c.json", "--estado", "e.json", "--json",
        ]))
        .unwrap();
        assert_eq!(op.config, PathBuf::from("c.json"));
        assert_eq!(op.estado, Some(PathBuf::from("e.json")));
        assert!(op.json);
        assert!(
            ler_args(&a(&["--checar"]))
                .unwrap_err()
                .contains("--config")
        );
        assert!(ler_args(&a(&["--config", "c"])).is_err());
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
