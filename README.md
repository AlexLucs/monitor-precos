# Monitor de Preços (Mateus Mais)

Aplicativo para Windows, em Rust, que checa preços no Mateus Mais, avisa mudanças,
mostra o histórico e gerencia produtos e lojas. Substitui, ao final, o
`mateusmais_to_rss` do RSS Guard.

## Situação

Fase 0: prova técnica descartável em [`prototipos/fase0`](prototipos/fase0/README.md).

## Compilação

O `.exe` é gerado pelo GitHub Actions numa máquina Windows
(workflow [Fase 0](.github/workflows/fase0.yml)):

- cada envio para `main` gera o `.exe` como artefato da execução (aba Actions);
- "Run workflow" com uma versão publica uma pré-release `fase0-vX.Y.Z` com o `.zip`.
