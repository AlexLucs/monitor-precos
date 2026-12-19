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

Antes de atualizar a estrutura do banco ou de apagar o histórico de um produto, o app guarda
uma cópia do banco na pasta `copias`, ao lado dele (as 3 mais recentes de cada tipo).

Na primeira execução o Windows pode mostrar "o Windows protegeu o computador"
(o `.exe` não tem assinatura digital paga): clique em **Mais informações → Executar assim
mesmo**.

O app procura versões novas uma vez por dia (dá para desligar em Ajustes) e se atualiza
com um clique.

## Como usar

1. **Lojas:** digite seu CEP, busque as lojas e marque as que quer acompanhar.
2. **Cadastro:** busque produtos pelo nome ou código de barras e adicione.
3. **Produtos:** a vitrine mostra o menor preço de cada produto agora; clique para ver o
   histórico.
4. **Ajustes:** intervalo das checagens, tempo mínimo entre avisos, tema, iniciar com o
   Windows.

O app fica na bandeja do Windows (perto do relógio); para fechar de vez, use **Sair** no
menu do ícone.

## Privacidade

Nada sai do seu computador além das consultas de preço ao Mateus Mais, da busca do CEP
(AwesomeAPI) e da procura por atualizações no GitHub. Localização, produtos e histórico
ficam só no banco local.

## Compilar

Precisa do [Rust](https://rustup.rs) (estável).

```powershell
cargo build --release
.\target\release\monitor-precos.exe
```

Linha de comando: `monitor-precos --help`.

Estrutura: `crates/nucleo` (regras de preço e aviso), `crates/mateus` (API do site),
`crates/dados` (banco SQLite), `crates/app` (janela, agenda, bandeja). O CI
([App](.github/workflows/app.yml)) roda fmt, clippy e testes no Windows e gera o
instalador; o workflow [Versão](.github/workflows/versao.yml) publica uma Release.

## Licença

[MIT](LICENSE).
