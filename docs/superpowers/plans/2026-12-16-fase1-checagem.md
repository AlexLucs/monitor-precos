# Fase 1: checagem (núcleo + API) — plano de implementação

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** comando `monitor-precos --checar` que consulta a API do Mateus Mais em pedidos pequenos (fila com limite e jitter), aplica as regras de preço portadas do Python e imprime, por produto, menor preço, lojas e decisão de aviso, igual ao `--diagnostico` do Python.

**Architecture:** workspace Cargo com três crates: `nucleo` (regras puras, sem rede/disco/tela), `mateus` (HTTP, leitura das respostas, fila de pedidos) e `app` (binário: lê configuração/estado do Python só para leitura, chama `mateus` e `nucleo`, imprime). Nada é gravado na fase 1.

**Tech Stack:** Rust 1.95+ (edition 2024), `serde`/`serde_json` (JSON), `ureq` 3 (HTTP síncrono, gzip), threads do std (`std::thread::scope`) para a fila.

**Spec:** `docs/superpowers/specs/2026-12-16-fase1-checagem-design.md`. Referência de comportamento: `mateusmais_to_rss_v8.py` (VERSAO 8.2) e `context.md` §4–§5, na pasta do projeto. Números de teste "T#" abaixo são os `@t(...)` do `autotestes()` do Python, na ordem em que aparecem.

## Global Constraints

- Dinheiro em centavos inteiros (`i64`) em tudo que sai do núcleo. O `f64` da API só existe na leitura do hit e nas contas de conversão que o Python faz em float (`_por_unidade_base`, `campanha.unitario`), arredondadas a centavos no mesmo ponto em que o Python arredonda.
- "Sem o produto", "sem estoque" e "sem resposta" são variantes distintas de enum; nunca `Option` ambíguo.
- Sem `unwrap`/`expect` em dados de rede, disco ou usuário (permitido em testes).
- Identificadores e comentários em português, comentários sem acento; textos ao usuário em pt-BR com acento.
- Versões fixadas com `=` no `Cargo.toml`; `Cargo.lock` versionado. Toda dependência nova com comentário: o que resolve e licença.
- Nada de coordenadas, `_config.json`, `_estado.json` ou respostas com localização no repositório. Coordenadas vêm de `dados/local.json` (ignorado pelo git) ou ficam ausentes.
- Antes de cada commit: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
- Mudanças de comportamento já aprovadas no desenho: no máximo **4** pedidos simultâneos (Python: 10); **jitter** 0–1500 ms antes de cada pedido e ordem embaralhada; teto de **60 pedidos/min**. Qualquer outra diferença em relação ao Python: parar e apresentar ao Leon.
- Constantes copiadas do Python: `MAX_CODIGOS_GRUPO=20`, `HITS_CODIGO=5`, `PRAZO_REDE_S=45`, `PRAZO_LOJAS_S=8`, `TIMEOUT_CONEXAO_S=4`, `TIMEOUT_OCIOSO_S=10`, `MAX_BYTES=5 MiB`, `MAX_DESCOMPRIMIDO=20 MiB`, `TOL_PRECO=0.005`, `CHECAGENS_PARA_SUMIDO=3`, `ESTREIA_ESPERA=3`, `ALVO_MODO="destacar"`, `JUNTAR_LOJAS_EQUIVALENTES=true`, `COMPARAR_POR_UNIDADE=true`, `PALAVRAS_EXCLUIDAS=[]`, `REPETIR_FALHAS_DO_LOTE=true`; caminhos, índices, `SERVICO="meilisearch"`, `FACETS` e `CABECALHOS` (com `User-Agent: mateusmais`) exatamente como no Python.

## Review Focus

1. **Resposta agrupada cortada ou com produto não pedido** — não pode virar "sem o produto"; a loja vai uma a uma (T44). Teste na Task 7.
2. **Loja sem resposta no meio de uma alta** — aumento não é avisado enquanto uma loja que falhou tinha preço menor (T19). Teste na Task 4.
3. **Número estranho da API** (`"9,90"`, `true`, `null`, `NaN`, `"inf"`, preço 0 ou negativo) — nunca vira preço (T25). Teste na Task 1.
4. **Mais de 20 produtos e várias lojas** — divididos em blocos de 20 por loja, nunca mais de 4 pedidos ao mesmo tempo, todos dentro do prazo de 45 s (T42 + teste de concorrência). Teste na Task 7.
5. **Arquivo de estado do Python ausente ou ilegível** — `--checar` roda como primeira checagem e avisa, sem quebrar. Teste na Task 9.

---

## Estrutura de arquivos

```
Cargo.toml                        workspace (members = crates/*), [workspace.dependencies] fixadas
crates/nucleo/src/lib.rs          reexporta os módulos
crates/nucleo/src/valores.rs      num, centavos, reais, normalizar, palavras, medida_base
crates/nucleo/src/hit.rs          Hit (leitura tolerante), preco_por, disponivel, medida, campanha, link
crates/nucleo/src/resumo.rs       PorLoja, grupos_equivalentes, linhas, resumir -> Resumo
crates/nucleo/src/decisao.rs      EstadoProduto, processar -> Decisao
crates/mateus/src/lib.rs
crates/mateus/src/constantes.rs   caminhos, índices, cabeçalhos, limites
crates/mateus/src/resposta.rs     hits_ou_none, todos_hits (arquivo), limpeza de texto
crates/mateus/src/http.rs         requisitar com prazo, limites de bytes, reuso de conexão
crates/mateus/src/fila.rs         despacho com limite, jitter, teto por minuto
crates/mateus/src/consulta.rs     por_codigo em 3 etapas, confiavel
crates/mateus/src/lojas.rs        lojas_api, juntar_lojas, lojas_ext
crates/mateus/tests/servidor.rs   servidor HTTP local de teste (std::net)
crates/app/src/main.rs            argumentos e saída
crates/app/src/config.rs          leitura do _config.json e _estado.json do Python
.github/workflows/app.yml         CI do workspace em windows-2025, .exe como artefato
```

`prototipos/fase0` fica fora do workspace (`exclude`).

---

### Task 1: Workspace e valores básicos

**Files:** Create `Cargo.toml`, `crates/nucleo/Cargo.toml`, `crates/nucleo/src/{lib.rs,valores.rs}`. Modify `.gitignore` (adicionar `dados/`).

**Interfaces — Produces:**
- `pub fn num(v: &serde_json::Value) -> Option<f64>` — número ou texto com vírgula; `bool`/`null`/não finito → `None`.
- `pub fn centavos(reais: f64) -> i64` — `round(v*100)` (round half away from zero, como `round` do Python 3 NÃO: Python usa banker's rounding; usar `(v*100.0).round_ties_even()` para igualar).
- `pub fn reais(c: i64) -> String` — `"1.249,90"` (sem "R$", como o Python).
- `pub fn normalizar(t: &str) -> String`; `pub fn palavras(t: &str) -> Vec<String>`.
- `pub enum Unidade { L, Kg, Un }`; `pub struct Medida { pub valor: f64, pub unidade: Unidade }`; `pub fn medida_base(valor: &Value, tipo: &str) -> Option<Medida>` (tabela `UNIDADES` do Python).

- [ ] **Step 1: testes** em `valores.rs`: `medida_1500ml_e_1_5_l` (T1: `1500 ML` → 1,5 L; `500 G` → 0,5 kg; `"unidade"` → Un; `"xx"` → None); `reais_com_milhar` (T3: `0`→`"0,00"`, `124990`→`"1.249,90"`, `-60`→`"-0,60"`); `num_recusa_lixo` (T25: `"9,90"`→9.9, `true`/`null`/`"nan"`/`"inf"`→None); `centavos_arredonda_como_python` (`2.675`→267, `0.125`→12, `0.135`→14).
- [ ] **Step 2:** `cargo test -p nucleo` falha (funções ausentes).
- [ ] **Step 3:** implementar. `normalizar`: NFKD + remover não-ASCII + minúsculas + espaços colapsados; sem crate de Unicode — tabela de acentos do português (á à â ã ä é ê í ó ô õ ö ú ü ç e maiúsculas) é suficiente; registrar a escolha no comentário.
- [ ] **Step 4:** testes passam; fmt, clippy.
- [ ] **Step 5:** commit `nucleo: valores basicos`.

### Task 2: Hit e regras por loja

**Files:** Create `crates/nucleo/src/hit.rs`.

**Interfaces — Consumes:** Task 1. **Produces:**
- `pub struct Hit { pub barcode: String, pub nome: Option<String>, pub de: Option<f64>, pub por: Option<f64>, pub estoque: Option<f64>, pub sem_estoque_ok: bool, pub for_sale: Option<bool>, pub ativo: Option<bool>, pub granel: bool, pub porcao_g: Option<f64>, pub medida: Option<Medida>, pub market_id: Option<String>, pub object_id: Option<String>, pub foto: Option<String>, pub campanha: Option<Campanha> }`
- `impl Hit { pub fn de_json(v: &Value) -> Option<Hit> }` — `None` só se não for objeto; campos ausentes ficam `None`.
- `pub fn preco_por(h: &Hit) -> Option<f64>`; `pub fn disponivel(h: &Hit) -> bool`; `pub fn medida_hit(h: &Hit) -> Option<Medida>`
- `pub struct Campanha { pub id: String, pub titulo: String, pub inicio: Option<String>, pub fim: Option<String>, pub unitario: Option<f64>, pub leve: Option<f64> }` — calculada em `de_json` com as regras de `campanha()` do Python.
- `pub fn url_http(u: &str) -> Option<String>`; `pub fn link_produto(market_id: &str, object_id: &str) -> String` (escapa tudo que não é unreserved).
- `pub fn melhor_hit(hits: &[Hit], bc: &str) -> Option<Hit>`

- [ ] **Step 1: testes**: T4 (`campaignsData: {}` → None; leve 6 ganhe 2 com preço 9,00 → unitário 6,00, `leve=6`); T6 (granel com `bulk_portion` 1600 → 1,6 kg; sem granel usa `measure`); T48 (`javascript:x` → None; link com `oid="a/b?c"` → `.../a%2Fb%3Fc`); T37 (nome com caractere de controle é limpo); `melhor_hit` prefere disponível e mais barato; `disponivel` com `for_sale:false`, estoque 0 com e sem `available_without_stock`, estoque ausente.
- [ ] **Step 2:** falham. **Step 3:** implementar. **Step 4:** passam + fmt/clippy. **Step 5:** commit `nucleo: hit, campanha e disponibilidade`.

### Task 3: Resumo por produto

**Files:** Create `crates/nucleo/src/resumo.rs`.

**Interfaces — Consumes:** Tasks 1–2. **Produces:**
- `pub enum PorLoja { Hit(Hit), SemProduto, SemResposta }`
- `pub struct Loja { pub id: String, pub nome: String }` (ordem = ordem da configuração)
- `pub fn grupos_equivalentes(lojas: &[Loja], ext: &HashMap<String,String>, dados: &[HashMap<String, PorLoja>]) -> Vec<Vec<String>>`
- `pub struct Linha { pub ids: Vec<String>, pub nome: String, pub hit: Option<Hit>, pub falha: bool, pub disp: bool, pub por: Option<i64>, pub de: Option<i64>, pub por_emb: Option<i64>, pub sem_medida: bool }` (preços em centavos; `por`/`de` já na unidade base quando houver)
- `pub struct Resumo { pub linhas: Vec<Linha>, pub menor: Option<i64>, pub mais_baratas: Vec<usize>, pub link: String, pub camps: Vec<(Campanha, Vec<String>)>, pub camps_fora: Vec<String>, pub por_unidade: Option<Unidade>, pub sem_dados: bool }`
- `pub fn resumir(lojas: &[Loja], medida_cfg: Option<Medida>, por_loja: &HashMap<String, PorLoja>, grupos: &[Vec<String>]) -> Resumo`

Empate de menor: `|por - menor| < TOL_PRECO` em reais equivale a igualdade em centavos. Ordenação final das linhas como em `resumir()` do Python.

- [ ] **Step 1: testes**: T5 (empate 9,00/9,00, loja sem estoque 8,00 fora, `SemResposta` e `SemProduto` distintos → `menor=900`, 2 mais baratas); T7 (salmão: porção 1,6 kg a 175,82 vs venda por kg 109,89 → ambos 10989/kg); T8 parte do resumo (porções diferentes não juntam lojas); T9 (mesmo ext e dados iguais juntam; estoque diferente separa; um com hit e outro sem separa); T38 (campanha diferente separa; campanha só na segunda não some); kg com L não se compara (fica preço de embalagem); `sem_dados` quando todas `SemResposta`.
- [ ] **Step 2–5:** falham → implementar → passam → commit `nucleo: resumo e lojas equivalentes`.

### Task 4: Decisão de aviso

**Files:** Create `crates/nucleo/src/decisao.rs`.

**Interfaces — Consumes:** Task 3. **Produces:**
- `pub struct EstadoProduto { pub menor: Option<Option<i64>>, pub precos: HashMap<String,i64>, pub camps: Vec<String>, pub lojas: Option<Vec<String>>, pub sumido: u32, pub aviso_sumido: bool, pub espera: u32 }` (`menor: None` = nunca aceito; `Some(None)` = avisado como sumido) — espelha `publicado[bc]` do Python.
- `pub enum Motivo { Novo, Mudou, Igual, Sumido, AvisoSumido, SemDados, Estreia, Parcial }`
- `pub enum TipoAviso { Preco { anterior: Option<i64>, novo: i64 }, CampanhaNova, Sumido, VoltouEstoque }`
- `pub struct Decisao { pub motivo: Motivo, pub avisos: Vec<TipoAviso>, pub abaixo_do_alvo: bool, pub nota: Option<String> }`
- `pub fn processar(estado: &mut EstadoProduto, resumo: &Resumo, alvo: Option<i64>, lojas_agora: &[String], nomes: &HashMap<String,String>) -> Decisao` — mesma ordem de passos de `processar_produto` do Python, sem histórico nem feed. Alta e queda geram o mesmo `TipoAviso::Preco`. `ALVO_MODO="destacar"`: nunca filtra.

- [ ] **Step 1: testes**: T10 (primeira vez `Novo`, igual `Igual`, mudou `Mudou`); T11 (campanha nova avisa sem mudar preço; a mesma não repete); T13 (`abaixo_do_alvo` só estritamente abaixo); T14 (sumido: aviso só na 3ª checagem, uma vez; a volta avisa); T16 (sem dados não mexe no estado); T19 (alta com a mais barata sem resposta → `Parcial`, estado intacto; queda → `Mudou`); T20 (falha parcial não conta como sumido; campanha de loja sem resposta não volta como nova); T40 (campanha só conta com estoque; a que perde estoque não volta como nova); T46 (estreia com loja sem resposta espera 3 checagens, na 4ª sai com nota "1 loja sem resposta: X. O menor preço pode ser outro."); T55 parte (conjunto de lojas mudou → nota "Lojas monitoradas alteradas…" uma vez).
- [ ] **Step 2–5:** falham → implementar → passam → commit `nucleo: decisao de aviso`.

### Task 5: Leitura das respostas

**Files:** Create `crates/mateus/{Cargo.toml,src/lib.rs,src/constantes.rs,src/resposta.rs}`.

**Interfaces — Produces:**
- `pub fn hits_ou_none(v: &Value) -> Option<Vec<Value>>` — falta `hits` = `None` (sem resposta); lista vazia = `Some(vec![])`.
- `pub fn todos_hits(v: &Value) -> Vec<Value>` — busca, lote, HAR e o formato do `--salvar` do Python.
- `pub fn limpar_json(v: Value) -> Value` — tira caracteres de controle e surrogates de textos.
- constantes do Python em `constantes.rs` (Global Constraints).

- [ ] **Step 1: testes**: T22 (sub-busca sem `hits` → None; `hits: []` → vazio); `todos_hits` lê HAR e `{"respostas":[{"json":…}]}`; T37 (controle removido).
- [ ] **Step 2–5:** falham → implementar → passam → commit `mateus: leitura das respostas`.

### Task 6: HTTP com prazo e limites

**Files:** Create `crates/mateus/src/http.rs`, `crates/mateus/tests/servidor.rs`.

**Interfaces — Produces:**
- `pub struct Resposta { pub ok: bool, pub http: Option<u16>, pub json: Option<Value>, pub erro: String, pub tempo: Duration, pub baixado: u64 }`
- `pub struct Cliente` (um `ureq::Agent` com reuso de conexões, timeouts de conexão 4 s e ociosidade 10 s, gzip/deflate, `CABECALHOS`).
- `impl Cliente { pub fn novo(base: &str) -> Cliente; pub fn requisitar(&self, metodo: Metodo, caminho: &str, corpo: Option<&Value>, prazo: Instant) -> Resposta }` — nunca entra em pânico; prazo esgotado = `erro: "prazo de rede esgotado"`; corpo acima de `MAX_BYTES` lido ou `MAX_DESCOMPRIMIDO` descomprimido = erro; não-JSON = erro; HTTP fora de 2xx = `ok=false`.
- Servidor de teste: `fn servidor_local(responder: impl Fn(&str, &Value) -> (u16, Value, Duration) + Send + Sync + 'static) -> (String /*base*/, JoinHandle)` com `std::net::TcpListener` em `127.0.0.1:0`.

- [ ] **Step 1: testes** (em `tests/servidor.rs`): T45 (conexão fechada pelo servidor é trocada e o pedido sai); T47 (prazo vale na leitura: servidor que demora 3 s com prazo de 1 s → erro em ~1 s); resposta maior que o limite → erro; resposta não-JSON → erro; HTTP 500 com JSON → `ok=false`, `http=Some(500)`.
- [ ] **Step 2–5:** falham → implementar → passam → commit `mateus: http com prazo e limites`.

Dependência: `ureq = "=3.x.y"` (versão mais recente na hora; MIT/Apache; HTTP síncrono, sem runtime assíncrono, como decidido no `context.md`), features `gzip`, `json`. Se o `ureq` não permitir prazo absoluto por leitura, usar `timeout_global` por pedido = `min(prazo - agora, ...)`.

### Task 7: Fila, jitter e consulta por código

**Files:** Create `crates/mateus/src/fila.rs`, `crates/mateus/src/consulta.rs`.

**Interfaces — Consumes:** Tasks 5–6. **Produces:**
- `pub struct Ritmo { pub max_simultaneos: usize /*4*/, pub jitter_max: Duration /*1500 ms*/, pub max_por_minuto: u32 /*60*/ }` com `Default`.
- `pub fn despachar<T: Send, R: Send>(tarefas: Vec<T>, ritmo: &Ritmo, sorteio: &mut Sorteio, f: impl Fn(T) -> R + Sync) -> Vec<R>` — resultado na ordem de entrada; ordem de saída embaralhada; atraso aleatório antes de cada tarefa; nunca mais que `max_simultaneos` ao mesmo tempo; janela deslizante de 60 s respeita `max_por_minuto`.
- `pub struct Sorteio(u64)` (xorshift; semente fixa nos testes, relógio em produção) — evita dependência de `rand`.
- `pub struct Pedido { pub market_id: String, pub barcode: String }`
- `pub enum ResultadoLoja { Hits(Vec<Hit>), SemResposta }`
- `pub fn por_codigo(cliente: &Cliente, lojas: &[String], pedidos: &[Pedido], ritmo: &Ritmo, prazo: Instant) -> (Vec<ResultadoLoja>, Etapas)` — alinhado a `pedidos`; três etapas do Python (`agrupado`, `repetido`, `individual`); `Etapas` registra modos e repetições para a saída.
- `fn confiavel(pedidos: &[&Pedido], loja: &str, hits: &[Value], limite: usize) -> bool` — regra de `_confiavel` do Python.

- [ ] **Step 1: testes** (servidor local): T42 (45 produtos × 2 lojas → 3 blocos por loja, uma sub-busca por loja; produto ausente = lista vazia); T43 (só a loja que falhou é repetida; falhou de novo → uma a uma); T44 (resposta cheia até o limite ou com produto não pedido → a loja vai uma a uma, nunca "sem o produto"); `fila_respeita_limite` (servidor conta simultâneos com `AtomicUsize`; 30 tarefas → máximo observado ≤ 4); `fila_jitter_dentro_do_limite` (com `Sorteio(1)` os atrasos ficam em 0..=1500 ms e não são todos iguais); `fila_teto_por_minuto` (com `max_por_minuto=5` e tarefas instantâneas, a 6ª espera a janela; testar com relógio injetado, sem dormir 60 s).
- [ ] **Step 2–5:** falham → implementar → passam → commit `mateus: fila com jitter e consulta por codigo`.

### Task 8: Lojas da API

**Files:** Create `crates/mateus/src/lojas.rs`.

**Interfaces — Produces:**
- `pub struct LojaApi { pub id: String, pub nome: String, pub grupo: String, pub distancia: Option<f64>, pub ext: Option<String> }`
- `pub struct Local { pub latitude: f64, pub longitude: f64, pub codigo_ibge: String }` (lido de `dados/local.json` pelo app; nunca no repositório)
- `pub fn juntar_lojas(respostas: &[Value]) -> Vec<LojaApi>`
- `pub fn lojas_ext(cliente: &Cliente, local: &Local, monitoradas: &[String], prazo: Instant) -> Option<HashMap<String,String>>` — com e sem coordenadas, prazo próprio de 8 s.

- [ ] **Step 1: testes**: T57 (com e sem coordenadas juntam pelo id; a primeira decide grupo e código; distância da primeira que tiver); falha nas duas → None; respondeu sem as monitoradas → mapa vazio.
- [ ] **Step 2–5:** falham → implementar → passam → commit `mateus: lojas da api`.

### Task 9: Comando `--checar` e CI

**Files:** Create `crates/app/{Cargo.toml,src/main.rs,src/config.rs}`, `.github/workflows/app.yml`, `docs/fase1-comparar.md`.

**Interfaces — Consumes:** Tasks 1–8. **Produces:**
- `monitor-precos --checar --config <_config.json> [--estado <_estado.json>] [--local <local.json>] [--arquivo <respostas.json>] [--json]`
- `config::ler_config(caminho) -> Result<Config, String>` com as validações de `validar_config` do Python que afetam a checagem (lojas ativas, barcodes só dígitos, alvo positivo); produto sem barcode aparece como "sem código: fora da fase 1".
- `config::ler_estado(caminho) -> HashMap<String, EstadoProduto>` — ausente ou ilegível → vazio + aviso na saída.
- Saída texto por produto, no formato do `--diagnostico`: tabela por loja (nome, por, de, estoque), campanhas, `menor: R$ x,xx | ultimo publicado: … | link: …`, `nesta checagem: <motivo>` com os mesmos textos do Python; no fim: etapas, pedidos, tempo, erros. `--json`: o mesmo em JSON estável (para comparar por script).
- Nada é gravado em disco.

- [ ] **Step 1: testes** (`crates/app`, com `--arquivo` e arquivos sintéticos em `crates/app/tests/dados/`, sem localização): saída de dois produtos com uma loja sem resposta tem `Parcial`/`Mudou` nas linhas certas; estado ausente → todos `Novo` e aviso "estado não encontrado"; estado ilegível → idem com "estado ilegível"; config com barcode inválido → erro com o mesmo texto do Python.
- [ ] **Step 2–4:** falham → implementar → passam.
- [ ] **Step 5:** `app.yml`: igual ao `fase0.yml`, mas `working-directory: .`, `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --locked`, `cargo build --release -p app`, artefato `monitor-precos.exe`.
- [ ] **Step 6:** `docs/fase1-comparar.md`: como o Leon compara no Windows — (1) `python mateusmais_to_rss_v8.py --diagnostico --salvar` gera o arquivo de respostas; (2) `monitor-precos --checar --config _config.json --estado _estado.json --arquivo <respostas>`; (3) conferir por produto menor, lojas e "nesta checagem"; (4) rodar sem `--arquivo` para medir o tempo real.
- [ ] **Step 7:** commit `app: comando --checar e CI do workspace`; abrir PR.

---

## Fora deste plano

Banco e importação (fase 2), telas (3–4), agenda espalhada, intervalo mínimo entre avisos e avisos do Windows (fase 5), descoberta de código por busca de texto.
