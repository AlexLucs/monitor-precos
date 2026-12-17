# Fase 4: gerenciar pela janela — desenho

**Data:** 16/12/2026 · **Situação:** aguardando aprovação do usuário.

## Por quê
Hoje produtos e lojas só entram pela importação do Python. A fase 4 permite cuidar de
tudo pela janela, para o app ser usado por outras pessoas (cada uma com seu CEP).

## O que entra
1. **Produtos** (aba nova; a vitrine continua sendo a tela inicial):
   - Adicionar: digitar o nome ou o código de barras; o app busca nas lojas ativas
     (porta do `buscar_candidatos` do Python) e lista candidatos com foto, medida, preço
     mínimo e máximo e em quantas lojas está; ordem: todas as palavras primeiro, depois em
     mais lojas. Ao escolher, mostra o preço em cada loja (conferência) antes de gravar.
     Nome sugerido sem emoji, editável.
   - Editar: nome, alvo (aceita `3,50`, `3.50`, `1.249,90`), medida, intervalo próprio.
   - Pausar/ativar e ordem. Remover pede confirmação e pergunta se apaga o histórico
     (padrão: apagar, como no Python).
2. **Lojas:** campo de CEP; lista das lojas disponíveis para o local (API de lojas da
   fase 1), com distância; marcar quais monitorar e a ordem. Loja que some da API fica
   marcada "indisponível", nunca apagada sozinha.
3. **Avisos:** lista do banco (preço que sobe ou cai, campanha nova, produto sumido), mais
   recentes primeiro, filtro "não lidos", marcar lido/todos lidos; clique abre o histórico.
4. **Ajustes:** tema (salvo), CEP atual, intervalo geral (5 min a 30 dias) e o intervalo
   mínimo entre avisos (padrão 15 min). Na fase 4 só ficam gravados; a fase 5 usa.
   Ajustes ficam na tabela `meta` do banco.

## Regras
- Tudo grava numa transação; tela nunca trava (rede e banco em threads).
- Busca respeita a fila da fase 1 (jitter, teto por minuto).
- Nada de apagar histórico sem confirmação.

## Não faz parte
Bandeja, agenda automática, avisos do Windows, iniciar com o Windows (fase 5).

## Deixado para quem implementa
Layout exato dos formulários; limites da busca (padrão 20 resultados por loja, como o
Python).
