# Fase 0: prova de viabilidade no Windows

Protótipo **descartável**. Serve só para confirmar, no Windows, os pontos com mais
risco antes de escrever o aplicativo de verdade. Nada aqui acessa o site do
Mateus Mais: o preço e o histórico são simulados.

## Como obter o .exe

Aba **Actions** > execução mais recente de "Fase 0" > **Artifacts** >
`monitor-precos-fase0-...`. Descompacte numa pasta qualquer (ex.: `C:\Testes\fase0`)
e execute `monitor-precos-fase0.exe`. O Windows SmartScreen pode avisar que o app
não é reconhecido: "Mais informações" > "Executar assim mesmo".

## O que conferir

| # | Teste | Como | Esperado |
|---|---|---|---|
| 1 | Abertura | Abrir o .exe | Janela em menos de 1 s (o tempo aparece em Testes) |
| 2 | Bandeja | Clicar no X, ou em "Esconder na bandeja agora" | A janela some e o ícone verde fica na bandeja |
| 3 | Reabrir | Clique esquerdo no ícone da bandeja | A janela volta |
| 4 | Menu | Clique direito no ícone | Abrir, Enviar aviso de teste, Sair |
| 5 | Minimizar | Botão de minimizar | Também vai para a bandeja (pode desligar em Ajustes) |
| 6 | Aviso | "Enviar aviso de teste" | Aviso do Windows com o nome "Monitor de Preços (teste)" |
| 7 | Aviso clicável | Clicar no aviso, com a janela aberta e com ela escondida | A janela abre na tela **Gráfico** |
| 8 | Motor escondido | Deixar escondida alguns minutos (o motor checa a cada 60 s) | Avisos de "Preço mudou" continuam chegando; ao reabrir, o contador de checagens subiu |
| 9 | CPU | Ver "CPU do processo" em Testes depois de um tempo escondida | Perto de 0% |
| 10 | Gráfico | Tela Gráfico: rolar, arrastar, passar o mouse, duplo clique | Zoom, movimento, data e preço no cursor, volta ao todo |
| 11 | Instância única | Abrir o .exe de novo | Não abre outra cópia; a janela existente aparece |
| 12 | Iniciar com o Windows | Reiniciar o Windows (ou sair e entrar) | O app inicia escondido na bandeja |
| 13 | Desligar | Ajustes > desmarcar "Iniciar com o Windows" | A entrada some do registro; não inicia mais |
| 14 | Identificador | Ajustes > trocar para PowerShell e enviar aviso | Serve para comparar se o identificador próprio falhar |

Bom anotar também: memória usada (aparece em Testes) e se o aviso continua
clicável depois de ir para a Central de Notificações.

## O que ele grava

- Na pasta do .exe: `fase0_ajustes.txt` e `fase0_icone.png`.
- No registro do usuário (sem administrador):
  - `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, valor `MonitorPrecosFase0`
    (ligado por padrão na primeira execução);
  - `HKCU\Software\Classes\AppUserModelId\MonitorPrecos.Fase0` (nome e ícone dos avisos).

Para desfazer tudo: Ajustes > **Remover tudo que o teste gravou no registro**, sair
pelo menu da bandeja e apagar a pasta.

## Estrutura

| Arquivo | O que faz |
|---|---|
| `main.rs` | Instância única, ajustes, registro inicial, abre a janela |
| `app.rs` | Janela egui: Testes, Gráfico, Ajustes, Registro; fechar/minimizar para a bandeja |
| `plataforma.rs` | Windows: bandeja, aviso, registro, mostrar janela, CPU e memória |
| `motor.rs` | Thread que simula checagens e avisa, independente da janela |
| `sinal.rs` | Pedidos vindos da bandeja, do aviso e da segunda instância |
| `grafico.rs` | Dados sintéticos, degraus, datas e "R$" (com testes) |
| `ajustes.rs` | Ajustes em texto ao lado do .exe (com testes) |
| `icone.rs` | Ícone desenhado no código e PNG (com testes) |

## Dependências

| Crate | Para quê | Licença |
|---|---|---|
| eframe 0.38.1 (glow) | Janela e interface | MIT/Apache-2.0 |
| egui_plot 0.39.0 | Gráfico com zoom e cursor | MIT/Apache-2.0 |
| raw-window-handle 0.6.2 | Identificador da janela (já vem com o eframe) | MIT/Apache-2.0/Zlib |
| tray-icon 0.28.0 | Ícone e menu na bandeja | MIT/Apache-2.0 |
| tauri-winrt-notification 0.8.1 | Aviso do Windows com clique | MIT/Apache-2.0 |
| winreg 0.56.0 | Registro do usuário | MIT |
| windows-sys 0.61.2 | Win32 (já vem com o eframe) | MIT/Apache-2.0 |
