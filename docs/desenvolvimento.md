# Desenvolvimento

## Compilar

Precisa do [Rust](https://rustup.rs) (estável).

```powershell
cargo build --release
.\target\release\monitor-precos.exe
```

## Linha de comando

`monitor-precos --help` lista tudo: `--checar`, `--resumo`, `--importar <pasta>`, `--local <CEP>`,
`--banco <arquivo>`, `--bandeja`, `--versao`.

## Estrutura

- `crates/nucleo`: regras de preço e aviso, sem rede, tela ou disco
- `crates/mateus`: API do site
- `crates/dados`: banco SQLite
- `crates/app`: janela, agenda e bandeja
- `instalador`: instalador (Inno Setup)
- `novidades`: um arquivo por versão, que vai para o topo da Release

Antes de enviar: `cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings` e `cargo test --workspace`.

## GitHub Actions

- [App](../.github/workflows/app.yml): roda fmt, clippy e testes no Windows a cada PR. Pelo botão
  **Run workflow**, gera o `.exe` e o instalador de teste, guardados por 7 dias.
- [Versão](../.github/workflows/versao.yml): publica uma Release. Testa e compila ao mesmo
  tempo, em dois trabalhos; só publica se os dois derem certo.

## Imagens do README

Ficam em `docs/imagens`. Use sempre um banco de exemplo: nada de CEP, lojas ou produtos reais de alguém.
