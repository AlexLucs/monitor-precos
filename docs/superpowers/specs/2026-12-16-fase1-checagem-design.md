# Fase 1: checagem (núcleo + API) — desenho

**Data:** 16/12/2026 · **Situação:** aguardando aprovação do usuário.
Regras de preço, API e banco detalhados ficam no `context.md` do projeto; este
documento registra o que a fase 1 entrega e as decisões novas.

## Por quê

O sistema atual tem limite de itens, porque junta tudo num pedido só (140 consultas = 21 s).
o usuário quer, em ordem: **sem limite prático** (até ~100 produtos em várias lojas), **veloz** e,
depois, **mais bonito**. A fase 1 resolve o motor; a aparência é da fase 3.

## Objetivos da fase 1

1. Módulo `nucleo` (puro, sem rede/disco/tela): medida, preço, estoque, campanha, menor preço,
   lojas equivalentes e decisão de aviso, portados do Python **com os testes**.
2. Módulo `mateus`: cliente HTTP da API com consulta agrupada, divisão em pedidos pequenos,
   fila com limite de concorrência, jitter, prazos e repetição (regras do `context.md` §4).
3. Comando `monitor-precos --checar [--arquivo resposta.json] [--json]`: consulta (ou lê uma
   resposta gravada), aplica o núcleo e imprime menor preço, lojas e decisão por produto.
4. Equivalência: mesma resposta bruta no Python (`--arquivo`) e no Rust dá o mesmo resultado.

**Não faz parte da fase 1:** banco (fase 2), telas (3–4), agenda residente e avisos do Windows
(fase 5). As decisões de agenda e avisos abaixo ficam registradas para essas fases.

**Anti-objetivos:** mudar regra de preço sem apresentar antes; martelar o site; contornar
bloqueio deliberado.

## Abordagens consideradas (agenda)

| | Como | Troca |
|---|---|---|
| A. Fila com limite fixo | Tudo de uma vez, até N pedidos simultâneos | Simples; pico a cada checagem; avisos em resumo |
| B. Fila adaptativa | N sobe/desce conforme o site responde | Mais rápida; difícil de prever e testar |
| **C. Espalhada (escolhida)** | Cada produto tem seu horário; o motor checa o que venceu | Sem pico; exige agenda por produto |

**Escolha do usuário:** C, com intervalos previsíveis. A fila da A roda por baixo (despacho).
B fica como evolução possível.

## Decisões

### Pedidos (fase 1)
- Por loja, até 20 códigos por pedido; no máximo **4 pedidos simultâneos** (ajustável).
- **Jitter**: cada pedido sai com atraso aleatório de 0–1,5 s, e os pedidos não saem em
  ordem fixa. Objetivo: espalhar a carga e evitar rajadas regulares. Não serve para
  esconder bloqueio: se o site bloquear de propósito, o app para e mostra o erro.
- Teto geral de pedidos por minuto (padrão 60), ajustável.
- Repetição só das lojas sem resposta, como no Python; sem repetição agressiva.

### Agenda (fase 5, decidido agora)
- Intervalo **geral** e, opcionalmente, **por produto**; de 5 min a 30 dias.
- Próxima checagem = horário *previsto* + intervalo (não escorrega).
- Produtos com o mesmo intervalo são distribuídos ao longo dele; o horário de cada um
  recebe um jitter pequeno (até ±2% do intervalo, no máximo ±5 min), sem acumular deriva.
- O motor acorda a cada minuto, junta o que venceu, agrupa por loja e despacha.
- Após suspensão/PC desligado: cada atrasado é checado uma vez, espalhado nos minutos seguintes.
- "Checar agora" passa na frente sem mudar o ritmo.

### Avisos (fase 5, decidido agora)
- Alta e queda de preço geram o mesmo tipo de aviso.
- **Intervalo mínimo entre avisos do Windows** (padrão 15 min, ajustável, 0 = sempre na hora):
  a primeira mudança avisa na hora; as seguintes dentro do intervalo se acumulam e saem num
  único aviso-resumo quando ele termina.
- A lista Avisos registra cada mudança na hora, independentemente do intervalo.

## Restrições
Regras do `instrucoes-do-projeto.md`: dinheiro em centavos inteiros; "sem o produto",
"sem estoque" e "sem resposta" nunca se misturam; sem `unwrap` em dados externos;
dependência nova justificada; versões fixadas; fmt, clippy e testes antes de entregar;
nada de coordenadas ou respostas com localização no repositório.

## Estrutura
Workspace Cargo na raiz do repositório, com crates `nucleo`, `mateus` e `app` (o binário).
`prototipos/fase0` continua como está, fora do workspace.

## Deixado para quem implementa
Formato exato da saída do `--checar`; nomes internos; como gravar respostas de teste já
sem localização; escolha entre `ureq` com threads (proposta do `context.md`) e alternativa,
justificando.

## Pendências do usuário
Nenhuma para começar a fase 1. Coordenadas ficam fora do repositório (arquivo local
ignorado pelo git).
