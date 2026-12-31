# Monitor de Preços (Mateus Mais)

Aplicativo para Windows, feito em Rust, que acompanha preços de produtos nas lojas do
[Mateus Mais](https://mateusmais.com.br) da sua região. Ele checa sozinho em segundo plano,
avisa no Windows quando um preço sobe ou cai, mostra o histórico e compara produtos.

> Projeto pessoal, sem relação com o Grupo Mateus. Usa a mesma API pública que o site usa,
> com poucos pedidos e intervalos espaçados.

## Baixar

Na página de [Releases](../../releases/latest):

- **`MonitorPrecos-Setup-x.y.z.exe`**: instalador por usuário (não pede administrador).
  Os dados ficam em `%LOCALAPPDATA%\Monitor de Preços`.
- **`monitor-precos-x.y.z-portatil.exe`**: sem instalar. Crie uma pasta `dados` ao lado
  do `.exe` para guardar os dados ali.

Todo dia, a partir das 3h (ou cerca de 10 minutos depois de o app abrir), uma cópia do banco vai
para a pasta `copias`, ao lado dele, com a data no nome (`copia-diaria-2026-12-23.db`). Ficam as
3 mais novas. Elas estão no mesmo disco do banco: para se proteger da perda do disco, copie a
pasta para outro lugar.

Antes de atualizar a estrutura do banco ou de apagar o histórico de um produto, o app guarda
outra cópia na mesma pasta, à parte das diárias: as 3 mais recentes de antes de atualizar e,
por 30 dias, as de antes de apagar um histórico.

Na primeira execução o Windows pode mostrar "o Windows protegeu o computador"
(o `.exe` não tem assinatura digital paga): clique em **Mais informações → Executar assim
mesmo**.

O app procura versões novas uma vez por dia (dá para desligar em Ajustes) e se atualiza
com um clique.

## Como usar

### Primeiros passos

1. **Lojas:** digite seu CEP e clique em **Buscar lojas**. Aparecem as lojas que entregam
   na sua região; marque as que quer acompanhar, ajuste a ordem com ▲▼ e clique em
   **Salvar lojas**. **Escolher entre todas as lojas** abre a lista completa do site, por
   estado e cidade, para incluir lojas de fora da sua região.
2. **Cadastro:** busque um produto pelo nome (`coca zero 2l`) ou pelo código de barras
   (`7894900701517`) e clique em **Escolher**. Dá para definir um preço alvo e um
   intervalo próprio para cada produto.
3. Clique em **Checar agora** ou espere a primeira checagem automática.

Os campos de texto aceitam colar (Ctrl+V ou botão direito → Colar); o texto colado é limpo
de quebras de linha e caracteres invisíveis.

### Telas

O menu fica à esquerda; em janela estreita, só com os ícones. No pé dele, o tema claro, escuro ou automático.

| Tela | O que mostra |
|---|---|
| **Produtos** | Vitrine com o menor preço de cada produto agora. O selo verde (−11%) diz quanto o preço está abaixo da média dos últimos 30 dias; o cinza (+9%), quanto está acima. A etiqueta amarela marca o menor preço dos últimos 30 dias. ▼▲ mostram quanto o preço mudou em 30 dias. Filtra por abaixo da média, menor em 30 dias, em promoção ou sem estoque e ordena por maior desconto, mudança mais recente ou nome. Passe o mouse no cartão para ver as lojas e a hora da checagem. |
| **Histórico** | Gráfico do produto (7 dias a 1 ano, em R$ ou R$ por kg, L, 100 g ou 100 ml), preços de todas as lojas na última checagem (ou no ponto clicado) e resumo por dia. **Exportar** grava HTML e CSV com o nome, a data e a hora, sem trocar arquivos que já existem. |
| **Comparar** | Até 8 produtos da mesma unidade no mesmo gráfico, por R$/kg ou R$/L (por 100 g ou 100 ml quando todos são embalagens de até 500 g ou 500 ml). |
| **Cadastro** | Busca, inclusão, edição e remoção de produtos (remover guarda o histórico, a menos que você marque para apagar). |
| **Avisos** | Mudanças de preço, campanhas novas e produto sem estoque em todas as lojas. Mostra só os não lidos; **Todos** traz o resto. |
| **Lojas** | Lojas monitoradas, ordem, distância e se entregam no seu CEP. |
| **Ajustes** | Tema, intervalo geral, tempo mínimo entre avisos, repetição dos não confirmados, pausa dos avisos, alerta sonoro e volume, iniciar com o Windows, log em disco. |
| **Estatísticas** | Checagens por dia, erros e mudanças de preço em 1 semana, 15, 30 ou 90 dias. Clique numa coluna para ver só aquele dia; clique fora do gráfico para voltar. |
| **Sobre** | Versão, atualizações, pastas, links e **Copiar informações** para relatar um problema. |

### Linha de status

Embaixo da janela, à esquerda, o resultado da última checagem:
`✔ 14:20 · 132 produtos · ▼2 ▲0 · ⚠1` (hora, produtos checados, quedas, altas e pedidos
sem resposta; passe o mouse para os detalhes). À direita, quando será a próxima checagem e
se os avisos estão pausados.

### Avisos e sons

- O app avisa no Windows quando o menor preço sobe ou cai, quando aparece uma campanha nova
  e quando o produto fica sem estoque em todas as lojas. Avisos próximos se juntam dentro
  do tempo mínimo definido em Ajustes.
- **Repetição:** um aviso não confirmado aparece de novo após 1 hora, até 3 vezes, só enquanto
  você usa o computador. Confirme clicando na notificação, no botão **Entendi** dela ou marcando
  como lido na tela Avisos; fechar no X não confirma. Mude ou desligue em Ajustes.
- **Pausar:** em Ajustes ou no menu do ícone da bandeja (1, 3, 6, 12 horas ou até religar).
- **Alerta sonoro:** em Ajustes → **adicionar som…**, escolha um arquivo wav, mp3, ogg ou
  flac e dê um nome. O app guarda uma cópia na pasta `sons` dos dados; o × ao lado do nome
  remove a cópia (o arquivo original não muda). O volume vale para todos os sons.

### Bandeja

O app fica na bandeja do Windows (perto do relógio). Clique esquerdo abre a janela; o
direito tem Abrir, Checar agora, Pausar e **Sair** (fechar a janela só esconde, a menos que
você desligue isso em Ajustes).

### Onde ficam os dados

| | Instalado | Portátil |
|---|---|---|
| Banco, log, `falha.txt` (erros graves), sons | `%LOCALAPPDATA%\Monitor de Preços` | pasta `dados` ao lado do `.exe` |
| Cópias do banco | `copias` dentro da pasta dos dados | igual |

Tudo pode ser aberto pela tela **Sobre**.

### O antivírus reclamou

O `.exe` e o instalador não têm assinatura digital paga, e alguns antivírus com detecção
por comportamento marcam instaladores feitos com Inno Setup (que descompactam arquivos numa
pasta temporária). Confira o arquivo baixado com o `SHA256SUMS.txt` da Release:

```powershell
Get-FileHash .\MonitorPrecos-Setup-x.y.z.exe -Algorithm SHA256
```

Se preferir, use a versão portátil. O código-fonte está todo aqui e o executável é gerado
pelo GitHub Actions a partir dele.

## Privacidade

Nada sai do seu computador além das consultas ao Mateus Mais (preços, lojas e fotos dos
produtos), da busca do CEP (AwesomeAPI) e da procura por atualizações no GitHub. A
localização vai para o Mateus Mais quando você busca as lojas e, para conferir os códigos
delas, no máximo uma vez por dia ou quando as lojas ou o CEP mudam. Localização, produtos e histórico
ficam só no banco local.

## Compilar

Precisa do [Rust](https://rustup.rs) (estável).

```powershell
cargo build --release
.\target\release\monitor-precos.exe
```

Linha de comando (`monitor-precos --help`): `--checar`, `--resumo`, `--importar <pasta>`,
`--local <CEP>`, `--banco <arquivo>`, `--bandeja`, `--versao`.

Estrutura: `crates/nucleo` (regras de preço e aviso), `crates/mateus` (API do site),
`crates/dados` (banco SQLite), `crates/app` (janela, agenda, bandeja). O CI
([App](.github/workflows/app.yml)) roda fmt, clippy e testes no Windows a cada PR; pelo
botão **Run workflow**, gera o `.exe` e o instalador de teste, guardados por 7 dias. O
workflow [Versão](.github/workflows/versao.yml) publica uma Release.

## Licença

[MIT](LICENSE).
