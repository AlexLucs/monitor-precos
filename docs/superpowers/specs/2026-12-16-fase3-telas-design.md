# Fase 3: janela do app (ver) — desenho

**Data:** 16/12/2026 · **Situação:** aguardando aprovação do usuário.

## Por quê
o usuário quer o app "mais bonito" e veloz. A fase 3 abre a janela egui sobre o banco da fase 2,
só para **ver**; gerenciar (Produtos, Lojas, Avisos, Ajustes) é a fase 4.

## Decisões do usuário
- Visual com base no site do Mateus: azul `#1447E6` no topo, barra `#193CB8`, texto `#1D293D`,
  fundo `#F3F4F6`, cartões brancos arredondados, selo verde `#00A63E` "% OFF", faixa laranja
  `#FF5A1F` de campanha, fonte Work Sans (OFL, embutida). Sem logotipo nem nome do Mateus.
- Tela inicial = **maquete A (vitrine em cartões)**: produtos monitorados com o menor preço
  disponível agora (`/mnt/project-files/fase3/maquete-A-vitrine.png`).

## O que a fase 3 entrega
1. **Topo:** nome do app, CEP e nº de lojas, busca (filtra cartões), botão "Checar agora"
   (roda a checagem da fase 2 numa thread, sem travar a janela; grava no banco).
2. **Abas:** Produtos (vitrine), Histórico, Comparar. Avisos/Lojas/Ajustes aparecem
   desabilitadas até a fase 4.
3. **Cartão:** foto (baixada do site e guardada em cache em `dados\fotos`), "% OFF" quando há
   preço "de", faixa de campanha, nome, "de" riscado, menor preço e R$/unidade, loja mais
   barata (+N), minigráfico em degraus de 30 dias e variação desde o último aviso. Produto sem
   estoque em todas as lojas: cartão esmaecido "sem estoque". Ordenação: maior desconto,
   nome, menor preço, maior variação. Clique abre o Histórico do produto.
4. **Histórico:** gráfico em degraus (egui_plot), período 7/30/90/180 dias/1 ano, escala
   preço ou R$/unidade, linha do alvo, menor e maior anotados, lacuna sem estoque, trecho
   tracejado com mais de 24 h sem checagem, tabela por dia e exportação CSV (`;`, vírgula).
5. **Comparar:** até 8 produtos da mesma unidade no mesmo gráfico.
6. **Tema** claro (padrão, como o site), escuro e automático.
7. Rápido: primeiro quadro < 300 ms com 100 produtos; leituras do banco fora da thread da tela.

## Não faz parte
Cadastro/edição de produtos e lojas, lista de avisos, ajustes, bandeja, agenda e avisos do
Windows (fases 4–5). `--checar`, `--importar` e `--resumo` continuam funcionando.

## Abordagens
- **egui/eframe** (decidido na fase 0; 120 ms no PC do usuário) com egui_plot para gráficos.
- Alternativas (webview, Slint) descartadas na fase 0.

## Deixado para quem implementa
Estrutura dos módulos da tela, tamanho dos cartões (5 colunas em 1280 px, adapta à largura),
cache de fotos (tamanho e validade).
