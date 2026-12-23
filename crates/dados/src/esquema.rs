//! Migracoes numeradas. Cada uma roda uma vez, na ordem, dentro de uma transacao.

pub const MIGRACOES: &[&str] = &[
    r#"
CREATE TABLE lojas (
    market_id TEXT PRIMARY KEY,
    nome TEXT NOT NULL,
    ativa INTEGER NOT NULL DEFAULT 1,
    ordem INTEGER NOT NULL DEFAULT 0,
    ext TEXT
);
CREATE TABLE nomes_loja (
    market_id TEXT NOT NULL,
    nome TEXT NOT NULL,
    ate TEXT,
    PRIMARY KEY (market_id, nome)
);
CREATE TABLE produtos (
    barcode TEXT PRIMARY KEY,
    nome TEXT NOT NULL,
    medida_valor REAL,
    medida_unidade TEXT,
    alvo INTEGER,
    ativo INTEGER NOT NULL DEFAULT 1,
    ordem INTEGER NOT NULL DEFAULT 0,
    foto TEXT
);
CREATE TABLE checagens (
    id INTEGER PRIMARY KEY,
    inicio TEXT NOT NULL,
    fim TEXT NOT NULL,
    origem TEXT NOT NULL CHECK (origem IN ('agenda', 'manual', 'importada')),
    modo TEXT NOT NULL DEFAULT '',
    pedidos INTEGER NOT NULL DEFAULT 0,
    repetidos INTEGER NOT NULL DEFAULT 0,
    erros INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE resultados (
    checagem INTEGER NOT NULL REFERENCES checagens(id),
    barcode TEXT NOT NULL,
    menor INTEGER,
    de INTEGER,
    por_unidade INTEGER,
    motivo TEXT NOT NULL,
    marcas INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (checagem, barcode)
);
CREATE INDEX resultados_produto ON resultados (barcode, checagem);
CREATE TABLE precos (
    checagem INTEGER NOT NULL REFERENCES checagens(id),
    barcode TEXT NOT NULL,
    market_id TEXT NOT NULL,
    situacao TEXT NOT NULL CHECK (situacao IN
        ('ok', 'sem_estoque', 'sem_produto', 'sem_resposta', 'desconhecida')),
    por INTEGER,
    de INTEGER,
    por_cmp INTEGER,
    estoque REAL,
    porcao_g REAL,
    object_id TEXT,
    PRIMARY KEY (checagem, barcode, market_id)
);
CREATE TABLE campanhas (
    id TEXT NOT NULL,
    market_id TEXT NOT NULL,
    titulo TEXT NOT NULL,
    inicio TEXT,
    fim TEXT,
    PRIMARY KEY (id, market_id)
);
CREATE TABLE campanhas_checagem (
    checagem INTEGER NOT NULL REFERENCES checagens(id),
    barcode TEXT NOT NULL,
    campanha TEXT NOT NULL,
    market_id TEXT NOT NULL,
    PRIMARY KEY (checagem, barcode, campanha, market_id)
);
CREATE TABLE avisos (
    id INTEGER PRIMARY KEY,
    checagem INTEGER NOT NULL REFERENCES checagens(id),
    barcode TEXT NOT NULL,
    quando TEXT NOT NULL,
    tipo TEXT NOT NULL,
    anterior INTEGER,
    novo INTEGER,
    texto TEXT NOT NULL,
    lido INTEGER NOT NULL DEFAULT 0,
    notificado INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE estado_produto (
    barcode TEXT PRIMARY KEY,
    tem_menor INTEGER NOT NULL,
    menor INTEGER,
    precos TEXT NOT NULL,
    camps TEXT NOT NULL,
    lojas TEXT,
    sumido INTEGER NOT NULL,
    aviso_sumido INTEGER NOT NULL,
    espera INTEGER NOT NULL
);
"#,
    r#"
ALTER TABLE produtos ADD COLUMN intervalo_min INTEGER;
ALTER TABLE produtos ADD COLUMN removido INTEGER NOT NULL DEFAULT 0;
ALTER TABLE lojas ADD COLUMN disponivel INTEGER NOT NULL DEFAULT 1;
ALTER TABLE lojas ADD COLUMN distancia REAL;
CREATE INDEX avisos_lido ON avisos (lido, id);
"#,
    // 3 (0.5.3): ultima checagem com resultado de cada produto (evita percorrer o historico),
    // base de comparacao dos precos e indices para o periodo e para apagar checagens
    r#"
ALTER TABLE produtos ADD COLUMN ultima_checagem INTEGER;
ALTER TABLE resultados ADD COLUMN base TEXT;
ALTER TABLE estado_produto ADD COLUMN base TEXT;
CREATE INDEX checagens_inicio ON checagens (inicio);
CREATE INDEX avisos_checagem ON avisos (checagem);
UPDATE produtos SET ultima_checagem = (
    SELECT c.id FROM resultados r JOIN checagens c ON c.id = r.checagem
    WHERE r.barcode = produtos.barcode AND r.motivo != 'sem_dados'
    ORDER BY c.inicio DESC, c.id DESC LIMIT 1);
"#,
    // 4 (0.5.6): repeticao dos avisos nao confirmados. mostrado_em (unix) vazio = nunca
    // repete: vale para os avisos anteriores e para os que chegam com os avisos pausados
    r#"
ALTER TABLE avisos ADD COLUMN confirmado INTEGER NOT NULL DEFAULT 0;
ALTER TABLE avisos ADD COLUMN repeticoes INTEGER NOT NULL DEFAULT 0;
ALTER TABLE avisos ADD COLUMN mostrado_em INTEGER;
CREATE INDEX avisos_barcode ON avisos (barcode, checagem);
"#,
];
