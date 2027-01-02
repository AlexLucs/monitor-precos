# Monitor de Preços

App Windows em Rust (egui, SQLite) que acompanha preços do Mateus Mais. Responda em português do Brasil.

## Onde fica cada coisa
| Preciso de | Lugar |
|---|---|
| Regras de preço e aviso, sem rede, tela ou disco | `crates/nucleo` |
| API do site, CEP, fila de pedidos | `crates/mateus` |
| Banco, migrações (`esquema.rs`), importação | `crates/dados` |
| Agenda, bandeja, sons, atualização, `--checar` | `crates/app/src` |
| Janela e abas | `crates/app/src/tela` (regras sem egui em `modelo.rs`) |
| Compilar, linha de comando, Actions | `docs/desenvolvimento.md` |
| Por que foi feito assim | `docs/superpowers/specs/`, só o da fase em questão |
| Como o usuário usa | `README.md` |

Cada `.rs` começa com um resumo em `//!`. Para achar o arquivo: `grep -rm1 '^//!' crates --include=*.rs`.

## Antes de enviar
`cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings` e `cargo test --workspace`. O que só funciona no Windows e não foi testado, diga.

- Migração de banco nova entra no fim de `esquema.rs`; não altere as que já existem.
- Versão nova: um arquivo em `novidades/`, em linguagem simples. Quem troca o número e publica é o workflow "Versão", pelo botão.
- Repositório público: nada de CEP, lojas, produtos reais de alguém nem tokens, inclusive nas imagens.

## Economia de contexto
- Arquivo com mais de 500 linhas (`banco.rs`, `tela/mod.rs`, `agenda.rs`): ache o trecho com `grep -n` e leia só ele.
- Não abra `Cargo.lock`, `prototipos/` nem `docs/superpowers/plans/` sem necessidade.
- Saída do cargo: filtre antes; mostre só os erros e o resumo.
- Não acompanhe pull request automaticamente sem pedido.
