# Monitor de Preços (Mateus Mais)

Aplicativo para Windows que acompanha os preços dos produtos que você escolher nas lojas do
[Mateus Mais](https://mateusmais.com.br) da sua região. Ele checa sozinho em segundo plano, avisa
quando um preço muda, guarda o histórico e compara produtos.

![Tela Produtos, com o menor preço de cada produto](docs/imagens/produtos.png)

> Projeto pessoal, sem relação com o Grupo Mateus. As imagens usam produtos, lojas e preços de exemplo.

**Neste guia:** [Instalar](#instalar) · [Primeiros passos](#primeiros-passos) ·
[As telas](#as-telas) · [Avisos e sons](#avisos-e-sons) · [Bandeja](#ícone-perto-do-relógio) ·
[Atualizar](#atualizar) · [Seus dados](#seus-dados-e-cópias) · [Problemas comuns](#problemas-comuns)

## Instalar

Abra a página de [Releases](../../releases/latest) e baixe um dos dois arquivos:

| Arquivo | Para quem | Onde ficam os dados |
|---|---|---|
| `MonitorPrecos-Setup-x.y.z.exe` | **Recomendado.** Instala só para você, sem pedir administrador. | `%LOCALAPPDATA%\Monitor de Preços` |
| `monitor-precos-x.y.z-portatil.exe` | Para usar sem instalar, até de um pendrive. | Na pasta `dados`, ao lado do `.exe`. **Crie essa pasta antes de abrir.** Sem ela, vale o mesmo lugar do instalado. |

Na primeira vez, o Windows pode mostrar **"O Windows protegeu o computador"**, porque o arquivo não
tem assinatura digital paga. Clique em **Mais informações** e depois em **Executar assim mesmo**.

<img src="docs/imagens/smartscreen-1.png" alt="Aviso do Windows com o link Mais informações" width="380"> <img src="docs/imagens/smartscreen-2.png" alt="O mesmo aviso, com o botão Executar assim mesmo" width="380">

No instalador, escolha se quer um atalho na área de trabalho e clique em **Avançar**.

<img src="docs/imagens/instalador.png" alt="Instalador, com a opção de criar atalho na área de trabalho" width="520">

## Primeiros passos

### 1. Escolha as lojas

Em **Lojas**, digite seu CEP e clique em **Buscar lojas**. Ligue as que quer acompanhar, use as
setas para mudar a ordem e clique em **Salvar lojas**. Para incluir uma loja de outra região, use
**Escolher entre todas as lojas**.

![Tela Lojas, com o CEP e a lista de lojas](docs/imagens/lojas.png)

### 2. Cadastre os produtos

Em **Cadastro**, busque pelo nome (`coca zero 2l`) ou pelo código de barras e clique em
**Escolher** no produto certo.

![Busca de um produto na tela Cadastro](docs/imagens/cadastro.png)

O lápis abre a edição, em que você pode definir:

- **Alvo:** o preço que você quer pagar. Quando o preço fica abaixo dele, o cartão ganha a marca **alvo**.
- **Intervalo próprio:** para checar aquele produto mais ou menos vezes que os outros.

<img src="docs/imagens/editar.png" alt="Janela Editar produto, com nome, medida, alvo e intervalo" width="520">

### 3. Faça a primeira checagem

Clique em **Checar agora**, no alto do menu. Daí em diante o app checa sozinho, no intervalo
definido em Ajustes. A linha de baixo mostra a última checagem e quando será a próxima.

## As telas

### Produtos

Mostra o menor preço de cada produto entre as suas lojas. Clique num cartão para abrir o histórico.

| No cartão | O que quer dizer |
|---|---|
| **−11%** em verde | O preço está 11% abaixo da média dos últimos 30 dias. |
| **+5%** em cinza | O preço está 5% acima dessa média. |
| Preço em **amarelo** | É o menor preço dos últimos 30 dias. |
| **alvo** | O preço está abaixo do alvo que você definiu. |
| **▼ 11%** ou **▲ 7%** | Quanto o preço mudou em 30 dias. |
| **+1** depois da loja | Mais uma loja tem o mesmo preço. |
| **preço de 28/12** | As checagens depois dessa data não tiveram resposta completa; vale o último preço confiável. |

A média conta o tempo em que cada preço valeu: um preço que durou 20 dias pesa mais que um de 2 dias.

Passe o mouse no cartão para ver as lojas e a hora da checagem. No alto, filtre (abaixo da média,
menor em 30 dias, com campanha, sem preço), busque pelo nome ou mude a ordem.

![Detalhes que aparecem ao passar o mouse num cartão](docs/imagens/dica.png)

### Histórico

O gráfico do preço em até 1 ano, com o menor, o maior e a média do período. Dá para trocar entre o
preço da embalagem e o preço por kg, L, 100 g ou 100 ml. A linha tracejada é o seu alvo.

![Histórico de um produto em 90 dias](docs/imagens/historico.png)

**Para ver o preço numa data,** clique em qualquer lugar do gráfico. O app marca a checagem daquele
momento, ou a anterior mais próxima, e mostra os preços de cada loja nela.

**Para voltar à última checagem,** clique em **× Voltar à última checagem**, aperte **Esc** ou
clique de novo no ponto marcado.

![Ponto marcado no gráfico e botão para voltar à última checagem](docs/imagens/ponto-marcado.png)

**Exportar** grava o gráfico (HTML) e os pontos (CSV, que abre no Excel).

### Comparar

Até 8 produtos no mesmo gráfico, pelo preço por kg, L, 100 g ou 100 ml. Assim dá para comparar
embalagens de tamanhos diferentes. Clique no **+** para incluir, no **×** para tirar um e em
**Limpar** para tirar todos. O clique no gráfico funciona como no Histórico.

![Três produtos comparados por litro](docs/imagens/comparar.png)

Só entram juntos produtos do mesmo tipo de medida (peso com peso, volume com volume).

### Avisos

As mudanças de preço, campanhas novas e produtos que acabaram ou voltaram. A tela abre com os não
lidos; **Todos** mostra o resto.

![Lista de avisos por dia](docs/imagens/avisos.png)

### Estatísticas

Checagens por dia, pedidos sem resposta e as maiores mudanças de preço. Clique num dia do gráfico
para ver só ele.

![Tela Estatísticas](docs/imagens/estatisticas.png)

### Ajustes

Tudo é salvo sozinho. Aqui ficam o intervalo entre checagens, os avisos, o som, o tema e a opção de
iniciar com o Windows.

![Tela Ajustes](docs/imagens/ajustes.png)

O tema também muda no pé do menu: claro, escuro ou automático.

![Tela Produtos no tema escuro](docs/imagens/escuro.png)

## Avisos e sons

![Notificação do Windows com o preço antigo, o novo e a loja](docs/imagens/notificacao.png)

- O app avisa no Windows quando o menor preço sobe ou cai, quando aparece uma campanha e quando o
  produto fica sem estoque em todas as lojas. Avisos próximos chegam juntos, numa notificação só.
- **Repetição:** um aviso não confirmado aparece de novo após 1 hora, até 3 vezes, só enquanto você
  usa o computador. Para confirmar, clique na notificação ou em **Entendi**, ou marque como lido na
  tela Avisos. Fechar no X não confirma.
- **Pausar:** em Ajustes ou no menu do ícone perto do relógio.
- **Som:** em Ajustes, escolha **adicionar som…** e um arquivo wav, mp3, ogg ou flac.

## Ícone perto do relógio

Fechar a janela não encerra o app: ele continua checando, com um ícone perto do relógio do Windows.
Se não aparecer, clique na setinha **^** ao lado do relógio.

- **Clique esquerdo:** abre a janela.
- **Clique direito:** Abrir, Checar agora, Pausar avisos e **Sair**, que encerra de verdade.

![Menu do ícone: Abrir, Checar agora, Pausar avisos e Sair](docs/imagens/bandeja.png)

## Atualizar

O app procura versões novas uma vez por dia. Quando houver, aparece **Versão x.y.z disponível**:
clique e escolha **Atualizar agora**. Ele baixa, confere o arquivo e abre de novo. Para procurar na
hora, vá em **Sobre** e clique em **Procurar agora**.

Seus produtos, histórico e ajustes continuam como estão.

## Seus dados e cópias

Em **Sobre** há botões que abrem as pastas de dados, cópias e sons.

O app guarda uma cópia por dia na pasta `copias` e mantém as 3 mais novas. Guarda outra antes de
apagar o histórico de um produto e antes de atualizar o banco. Elas ficam no mesmo disco: para se
proteger de um defeito nele, copie essa pasta para outro lugar de vez em quando.

**Para voltar a uma cópia:**

1. Em **Sobre**, abra a pasta **Dados**. Depois encerre o app: clique direito no ícone perto do
   relógio e **Sair**.
2. Mova para outra pasta o `monitor-precos.db` e, se existirem, o `monitor-precos.db-wal` e o
   `monitor-precos.db-shm`. Não apague até conferir o resultado.
3. Copie da pasta `copias` o arquivo do dia que você quer, cole na pasta de dados e mude o nome
   para `monitor-precos.db`.
4. Abra o app.

**Para desinstalar,** use Configurações → Aplicativos do Windows. O desinstalador pergunta se você
quer apagar também os seus dados.

## Problemas comuns

**O antivírus reclamou do instalador.** O arquivo não tem assinatura digital paga, e alguns
antivírus desconfiam disso. Para conferir se ele é o original, compare o resultado deste comando do
PowerShell com o `SHA256SUMS.txt` da Release:

```powershell
Get-FileHash .\MonitorPrecos-Setup-x.y.z.exe -Algorithm SHA256
```

**Um produto está "sem o produto" ou "sem estoque".** "Sem estoque" quer dizer que a loja vende,
mas acabou. "Sem o produto" quer dizer que nenhuma das suas lojas tem o item no site.

**Apareceu ⚠ na linha de baixo.** Algum pedido ficou sem resposta. Passe o mouse para ver os
detalhes; o app tenta de novo na próxima checagem.

**Não recebo avisos.** Veja em Ajustes se os avisos estão ligados e sem pausa, e se o "Não
incomodar" do Windows está desligado.

**Quero relatar um problema.** Em **Sobre**, clique em **Copiar** na linha "Informações do app" e
cole numa [issue](../../issues) com a descrição do que aconteceu.

## Privacidade

Produtos, histórico e localização ficam só no seu computador. O app acessa o Mateus Mais (preços,
lojas e fotos), a AwesomeAPI (busca do CEP) e o GitHub (versões novas). A localização vai para o
Mateus Mais para encontrar as lojas e conferir se elas continuam atendendo o seu endereço.

## Licença

[MIT](LICENSE). Para compilar ou mexer no código, veja [docs/desenvolvimento.md](docs/desenvolvimento.md).
