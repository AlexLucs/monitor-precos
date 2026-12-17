# Fase 5: bandeja, agenda e avisos do Windows — desenho

**Data:** 17/12/2026 · **Situação:** aguardando aprovação do usuário.

## Por quê
Até a fase 4 o app só checa quando alguém clica "Checar agora". A fase 5 faz ele trabalhar
sozinho em segundo plano, como o Python agendado fazia, e avisar pelo Windows.

## O que entra
1. **Agenda automática** (thread própria, só uma checagem por vez):
   - Cada produto ativo tem um "próximo horário" = última checagem + intervalo (o próprio
     ou o geral dos Ajustes). Produtos vencidos são checados juntos num lote, com a mesma
     fila da fase 1 (jitter, teto por minuto).
   - Para espalhar: na primeira vez, cada produto recebe um deslocamento fixo dentro do
     intervalo, calculado pelo código de barras (sempre o mesmo, então previsível).
   - O relógio é conferido a cada 30 s. Se o PC dormiu ou o app ficou fechado, o que
     venceu é checado uma vez ao voltar (sem repetir as checagens perdidas).
   - Sem internet: tenta de novo em 5 min, sem gerar aviso de "sumido".
2. **Bandeja do Windows:** ícone com menu: Abrir, Checar agora, Pausar avisos por 1 h,
   Sair. Clique duplo abre a janela. Fechar a janela (X) esconde na bandeja; só "Sair"
   encerra. Dica do ícone: próximo horário de checagem e avisos não lidos.
3. **Avisos do Windows** (notificação nativa):
   - Os avisos que o banco já gera (preço que sobe ou cai, campanha, sumido) viram
     notificação. Dentro do "tempo mínimo entre avisos" (padrão 15 min), os novos se
     juntam num único resumo ("3 produtos mudaram de preço: …").
   - Clicar na notificação abre a janela na aba Avisos.
   - Aviso mostrado no Windows fica marcado `notificado` no banco (não repete).
4. **Iniciar com o Windows:** ligado por padrão (decisão anterior), com opção nos Ajustes.
   Usa a chave do usuário `HKCU\...\Run` (sem precisar de administrador). Ao iniciar
   assim, abre direto na bandeja, sem mostrar a janela.
5. **Ajustes novos:** iniciar com o Windows, ficar na bandeja ao fechar, avisos ligados.
6. **Uma instância só:** abrir o .exe de novo só mostra a janela que já está rodando.

## Regras
- A linha de comando (`--checar`, `--resumo`, `--importar`) continua igual.
- Checagem da agenda e "Checar agora" nunca rodam ao mesmo tempo.
- Nada muda na regra dos avisos do Python; só a forma de mostrar.

## Como faço (minhas escolhas, com dependências novas justificadas)
- `tray-icon` (ícone e menu da bandeja, mesma família do eframe/winit).
- Notificação nativa do Windows via `tauri-winrt-notification` (leve, só Windows).
- Registro do Windows via `winreg` (só Windows).
- Versões fixadas com `=` na hora de implementar, conferidas na web.

## Não faz parte
Instalador, atualização automática e publicação de versão (fase 6, se você quiser).

## Deixado para quem implementa
Desenho do ícone (azul do Mateus com uma etiqueta de preço), texto exato das notificações.
