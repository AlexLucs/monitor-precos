# Fase 2: banco de dados — desenho

**Data:** 16/12/2026 · **Situação:** aguardando aprovação do usuário.
Tabelas e regras de importação detalhadas no `context.md` (§6).

## Por quê
O app precisa guardar sozinho lojas, produtos, checagens, preços, campanhas, avisos e o
estado de cada produto, para substituir o script Python. Sem isso não há histórico,
telas (fases 3–4) nem agenda (fase 5).

## Objetivos
1. Crate `dados`: SQLite (`rusqlite` com SQLite embutido) em `dados\monitor-precos.db` ao lado
   do .exe; migrações numeradas; consultas tipadas.
2. `--importar <pasta>`: lê cópias de `_config`, `_estado`, `_historico` e `_historico_arquivo`
   do Python e grava tudo. **Decisão do usuário: importação única; depois o app assume.**
   Mesmo assim, importar de novo não duplica (o banco recusa uma segunda importação
   e diz quando foi a primeira).
3. `--checar` grava checagem, preços, estado e avisos numa só transação (tudo ou nada).
   Lê lojas e produtos do banco; `--config/--estado` deixam de ser necessários.
4. `--resumo`: por produto, dias, checagens, menor e maior preço, para conferir a importação.

**Não faz parte:** telas, agenda, avisos do Windows, localização pela tela (fase 3+).
A localização continua por `--local` e passa a ficar guardada no banco (fora do repositório).

## Abordagens
- **SQLite com `rusqlite`** (escolhida): um arquivo, transações, consultas rápidas para
  gráficos e ~100 produtos por anos. Proposta do `context.md`.
- JSON como o Python: simples, mas lento e sem transação; é o que limita o script hoje.
- Banco servidor (Postgres etc.): exagero para um app de mesa.

## Regras
- Dinheiro em centavos; situação do preço `ok`, `sem_estoque`, `sem_produto`, `sem_resposta`,
  e `desconhecida` só para o histórico importado (lojas que o Python não guardou).
- Horário com fuso; "dia" segue o relógio do Windows.
- Guarda tudo, sem arquivamento.
- Banco aberto por outro processo: erro claro, nada gravado.
- Nenhum banco, cópia de dados ou coordenada no repositório.

## Deixado para quem implementa
Nomes internos, índices, formato exato do `--resumo`.
