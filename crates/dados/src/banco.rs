//! Abertura, migracao e leitura/gravacao do banco.

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use nucleo::decisao::EstadoProduto;
use nucleo::valores::{Medida, Unidade};
use rusqlite::{
    Connection, ErrorCode, OptionalExtension, Transaction, TransactionBehavior, params,
};
use serde_json::{Value, json};

use crate::esquema::MIGRACOES;

pub type Res<T> = Result<T, String>;

/// Texto de erro em pt-BR; "banco em uso" quando outro processo segura a escrita.
pub(crate) fn erro(e: rusqlite::Error) -> String {
    match e.sqlite_error_code() {
        Some(ErrorCode::DatabaseBusy) | Some(ErrorCode::DatabaseLocked) => {
            "banco em uso por outro programa; nada foi gravado".to_string()
        }
        _ => format!("erro no banco: {e}"),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LojaDb {
    pub market_id: String,
    pub nome: String,
    pub ativa: bool,
    /// external_code da API (lojas com o mesmo codigo podem ser equivalentes).
    pub ext: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProdutoDb {
    pub barcode: String,
    pub nome: String,
    pub medida: Option<Medida>,
    /// Centavos.
    pub alvo: Option<i64>,
    pub ativo: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origem {
    Agenda,
    Manual,
    Importada,
}

impl Origem {
    fn texto(self) -> &'static str {
        match self {
            Origem::Agenda => "agenda",
            Origem::Manual => "manual",
            Origem::Importada => "importada",
        }
    }
}

/// Situacao de um preco numa loja. Nunca se misturam.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Situacao {
    Ok,
    SemEstoque,
    SemProduto,
    SemResposta,
    /// So no historico importado: o Python guardava apenas as lojas mais baratas.
    Desconhecida,
}

impl Situacao {
    pub fn texto(self) -> &'static str {
        match self {
            Situacao::Ok => "ok",
            Situacao::SemEstoque => "sem_estoque",
            Situacao::SemProduto => "sem_produto",
            Situacao::SemResposta => "sem_resposta",
            Situacao::Desconhecida => "desconhecida",
        }
    }
    pub fn de_texto(s: &str) -> Option<Situacao> {
        Some(match s {
            "ok" => Situacao::Ok,
            "sem_estoque" => Situacao::SemEstoque,
            "sem_produto" => Situacao::SemProduto,
            "sem_resposta" => Situacao::SemResposta,
            "desconhecida" => Situacao::Desconhecida,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PrecoGravar {
    pub market_id: String,
    pub situacao: Option<Situacao>,
    /// Preco da embalagem, centavos.
    pub por: Option<i64>,
    pub de: Option<i64>,
    /// Preco na unidade de comparacao (o que decide o menor), centavos.
    pub por_cmp: Option<i64>,
    pub estoque: Option<f64>,
    pub porcao_g: Option<f64>,
    pub object_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CampanhaGravar {
    pub id: String,
    pub market_id: String,
    pub titulo: String,
    pub inicio: Option<String>,
    pub fim: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AvisoGravar {
    pub tipo: String,
    pub anterior: Option<i64>,
    pub novo: Option<i64>,
    pub texto: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ResultadoGravar {
    pub barcode: String,
    pub menor: Option<i64>,
    pub de: Option<i64>,
    pub por_unidade: Option<i64>,
    pub motivo: String,
    pub marcas: i64,
    pub precos: Vec<PrecoGravar>,
    pub campanhas: Vec<CampanhaGravar>,
    pub avisos: Vec<AvisoGravar>,
    /// Estado novo do produto; None = nao muda.
    pub estado: Option<EstadoProduto>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NovaChecagem {
    /// Horarios locais com fuso (RFC 3339); importados podem vir sem fuso.
    pub inicio: String,
    pub fim: String,
    pub origem: Origem,
    pub modo: String,
    pub pedidos: u32,
    pub repetidos: u32,
    pub erros: u32,
    pub resultados: Vec<ResultadoGravar>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Local {
    pub latitude: f64,
    pub longitude: f64,
    pub codigo_ibge: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResumoProduto {
    pub barcode: String,
    pub nome: String,
    pub dias: i64,
    pub checagens: i64,
    pub menor: Option<i64>,
    pub maior: Option<i64>,
    pub primeiro: Option<String>,
    pub ultimo: Option<String>,
}

/// Um ponto da serie de um produto (uma checagem).
#[derive(Debug, Clone, PartialEq)]
pub struct PontoSerie {
    pub checagem: i64,
    pub quando: String,
    pub menor: Option<i64>,
    pub de: Option<i64>,
    pub marcas: i64,
}

/// Preco de uma loja numa checagem (so lojas com o produto a venda).
#[derive(Debug, Clone, PartialEq)]
pub struct PrecoLoja {
    pub market_id: String,
    pub nome: String,
    /// Preco da embalagem, centavos.
    pub por: i64,
    pub de: Option<i64>,
    pub estoque: Option<f64>,
    /// Preco da mesma loja na checagem anterior, se tinha o produto.
    pub anterior: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PrecosLojas {
    pub checagem: i64,
    pub quando: String,
    pub linhas: Vec<PrecoLoja>,
}

/// O que a vitrine mostra de um produto: a ultima checagem com resultado.
#[derive(Debug, Clone, PartialEq)]
pub struct Cartao {
    pub barcode: String,
    pub nome: String,
    pub medida: Option<Medida>,
    pub alvo: Option<i64>,
    pub foto: Option<String>,
    /// Inicio da ultima checagem do produto.
    pub quando: Option<String>,
    /// Menor preco agora (unidade de comparacao), None = sem estoque em todas.
    pub menor: Option<i64>,
    pub de: Option<i64>,
    /// Preco por kg/L de produto a granel (o menor ja esta nessa unidade).
    pub granel: bool,
    /// Nomes das lojas com o menor preco.
    pub lojas: Vec<String>,
    pub campanhas: Vec<String>,
    /// Ultimo menor avisado (estado).
    pub avisado: Option<i64>,
    pub serie: Vec<PontoSerie>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AvisoDb {
    pub id: i64,
    pub barcode: String,
    pub nome: String,
    pub quando: String,
    pub tipo: String,
    pub anterior: Option<i64>,
    pub novo: Option<i64>,
    pub texto: String,
    pub lido: bool,
}

/// Produto na tela de gerenciar (inclui pausados; nao inclui removidos).
#[derive(Debug, Clone, PartialEq)]
pub struct ProdutoGerenciar {
    pub produto: ProdutoDb,
    pub intervalo_min: Option<i64>,
    pub foto: Option<String>,
    pub checagens: i64,
}

/// Loja na tela de lojas.
#[derive(Debug, Clone, PartialEq)]
pub struct LojaGerenciar {
    pub loja: LojaDb,
    pub disponivel: bool,
    pub distancia: Option<f64>,
}

#[derive(Debug)]
pub struct Banco {
    pub(crate) con: Connection,
    /// Arquivo do banco; None = em memoria (testes).
    caminho: Option<std::path::PathBuf>,
}

fn unidade_texto(u: Unidade) -> &'static str {
    match u {
        Unidade::L => "L",
        Unidade::Kg => "kg",
        Unidade::Un => "un",
    }
}

fn unidade_de(s: &str) -> Option<Unidade> {
    match s {
        "L" => Some(Unidade::L),
        "kg" => Some(Unidade::Kg),
        "un" => Some(Unidade::Un),
        _ => None,
    }
}

/// Copias de seguranca guardadas por motivo (as mais antigas saem).
const COPIAS_MANTIDAS: usize = 3;

/// Versao do esquema lida sem transacao (0 = banco novo, sem a tabela meta).
fn versao_em(con: &Connection) -> Res<usize> {
    let existe: bool = con
        .query_row(
            "SELECT count(*) > 0 FROM sqlite_master WHERE type = 'table' AND name = 'meta'",
            [],
            |r| r.get(0),
        )
        .map_err(erro)?;
    if !existe {
        return Ok(0);
    }
    Ok(meta_em(con, "versao")?
        .and_then(|v| v.parse().ok())
        .unwrap_or(0))
}

impl Banco {
    pub fn abrir(caminho: &Path) -> Res<Banco> {
        if let Some(pasta) = caminho.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(pasta).map_err(|e| format!("{}: {e}", pasta.display()))?;
        }
        let con = Connection::open(caminho).map_err(erro)?;
        // WAL: leitores (tela) e o gravador (checagem) nao se bloqueiam
        con.pragma_update(None, "journal_mode", "WAL")
            .map_err(erro)?;
        con.pragma_update(None, "synchronous", "NORMAL")
            .map_err(erro)?;
        Banco::preparar(con, Some(caminho.to_path_buf()))
    }

    pub fn em_memoria() -> Res<Banco> {
        Banco::preparar(Connection::open_in_memory().map_err(erro)?, None)
    }

    fn preparar(con: Connection, caminho: Option<std::path::PathBuf>) -> Res<Banco> {
        con.busy_timeout(Duration::from_secs(5)).map_err(erro)?;
        con.execute_batch("PRAGMA foreign_keys = ON;")
            .map_err(erro)?;
        let mut b = Banco { con, caminho };
        // so pega a trava de escrita quando ha migracao pendente
        let versao = versao_em(&b.con)?;
        if versao > MIGRACOES.len() {
            return Err(format!(
                "banco criado por uma versão mais nova do app (esquema {versao})"
            ));
        }
        if versao < MIGRACOES.len() {
            if versao > 0 {
                b.copia_de_seguranca(&format!("antes-esquema-{}", MIGRACOES.len()))?;
            }
            b.migrar()?;
        }
        Ok(b)
    }

    fn migrar(&mut self) -> Res<()> {
        let t = self
            .con
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(erro)?;
        t.execute_batch("CREATE TABLE IF NOT EXISTS meta (chave TEXT PRIMARY KEY, valor TEXT);")
            .map_err(erro)?;
        // relida dentro da trava: outra conexao pode ter migrado antes
        let versao: usize = meta_em(&t, "versao")?
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        if versao > MIGRACOES.len() {
            return Err(format!(
                "banco criado por uma versão mais nova do app (esquema {versao})"
            ));
        }
        for (i, sql) in MIGRACOES.iter().enumerate().skip(versao) {
            t.execute_batch(sql).map_err(erro)?;
            gravar_meta_em(&t, "versao", &(i + 1).to_string())?;
        }
        t.commit().map_err(erro)
    }

    /// Copia do banco inteiro (VACUUM INTO) em `copias/` ao lado dele, antes de uma mudanca
    /// que nao tem volta. Guarda as COPIAS_MANTIDAS mais novas de cada motivo.
    /// Banco em memoria: nada a copiar (None).
    pub fn copia_de_seguranca(&self, motivo: &str) -> Res<Option<std::path::PathBuf>> {
        let Some(caminho) = &self.caminho else {
            return Ok(None);
        };
        let pasta = caminho
            .parent()
            .map(|p| p.join("copias"))
            .unwrap_or_else(|| std::path::PathBuf::from("copias"));
        std::fs::create_dir_all(&pasta).map_err(|e| format!("{}: {e}", pasta.display()))?;
        let motivo: String = motivo
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        let quando = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let prefixo = format!("copia-{motivo}-");
        let destino = pasta.join(format!("{prefixo}{quando}.db"));
        let texto = destino.to_string_lossy().to_string();
        self.con
            .execute("VACUUM INTO ?1", [&texto])
            .map_err(|e| format!("cópia de segurança: {e}"))?;
        // as mais antigas do mesmo motivo saem (o nome termina no horario)
        let mut antigas: Vec<std::path::PathBuf> = std::fs::read_dir(&pasta)
            .map(|l| {
                l.flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| n.starts_with(&prefixo) && n.ends_with(".db"))
                    })
                    .collect()
            })
            .unwrap_or_default();
        antigas.sort_by_key(|p| {
            p.file_stem()
                .and_then(|n| n.to_str())
                .and_then(|n| n.rsplit('-').next())
                .and_then(|n| n.parse::<u128>().ok())
                .unwrap_or(0)
        });
        let sobra = antigas.len().saturating_sub(COPIAS_MANTIDAS);
        for p in antigas.into_iter().take(sobra) {
            let _ = std::fs::remove_file(p);
        }
        Ok(Some(destino))
    }

    pub fn versao(&self) -> Res<usize> {
        Ok(self
            .meta("versao")?
            .and_then(|v| v.parse().ok())
            .unwrap_or(0))
    }

    pub fn meta(&self, chave: &str) -> Res<Option<String>> {
        self.con
            .query_row("SELECT valor FROM meta WHERE chave = ?1", [chave], |r| {
                r.get(0)
            })
            .optional()
            .map_err(erro)
    }

    pub fn gravar_meta(&self, chave: &str, valor: &str) -> Res<()> {
        self.con
            .execute(
                "INSERT INTO meta (chave, valor) VALUES (?1, ?2)
                 ON CONFLICT(chave) DO UPDATE SET valor = excluded.valor",
                params![chave, valor],
            )
            .map(|_| ())
            .map_err(erro)
    }

    pub fn local(&self) -> Res<Option<Local>> {
        let Some(t) = self.meta("local")? else {
            return Ok(None);
        };
        let v: Value = serde_json::from_str(&t).map_err(|e| format!("local ilegível: {e}"))?;
        Ok(
            match (
                v.get("latitude").and_then(Value::as_f64),
                v.get("longitude").and_then(Value::as_f64),
                v.get("codigo_ibge").and_then(Value::as_str),
            ) {
                (Some(latitude), Some(longitude), Some(c)) => Some(Local {
                    latitude,
                    longitude,
                    codigo_ibge: c.to_string(),
                }),
                _ => None,
            },
        )
    }

    pub fn salvar_local(&self, l: &Local) -> Res<()> {
        let v =
            json!({"latitude": l.latitude, "longitude": l.longitude, "codigo_ibge": l.codigo_ibge});
        self.gravar_meta("local", &v.to_string())
    }

    /// Grava as lojas na ordem dada (insere ou atualiza; nome antigo vai para nomes_loja).
    pub fn salvar_lojas(&mut self, lojas: &[LojaDb]) -> Res<()> {
        let t = self.escrita()?;
        salvar_lojas_em(&t, lojas)?;
        t.commit().map_err(erro)
    }

    pub fn lojas(&self) -> Res<Vec<LojaDb>> {
        let mut s = self
            .con
            .prepare("SELECT market_id, nome, ativa, ext FROM lojas ORDER BY ordem, market_id")
            .map_err(erro)?;
        s.query_map([], |r| {
            Ok(LojaDb {
                market_id: r.get(0)?,
                nome: r.get(1)?,
                ativa: r.get(2)?,
                ext: r.get(3)?,
            })
        })
        .map_err(erro)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(erro)
    }

    /// Nomes anteriores de uma loja, do mais antigo ao mais novo.
    pub fn nomes_anteriores(&self, market_id: &str) -> Res<Vec<String>> {
        let mut s = self
            .con
            .prepare("SELECT nome FROM nomes_loja WHERE market_id = ?1 ORDER BY rowid")
            .map_err(erro)?;
        s.query_map([market_id], |r| r.get(0))
            .map_err(erro)?
            .collect::<Result<Vec<String>, _>>()
            .map_err(erro)
    }

    pub fn salvar_produtos(&mut self, produtos: &[ProdutoDb]) -> Res<()> {
        let t = self.escrita()?;
        salvar_produtos_em(&t, produtos)?;
        t.commit().map_err(erro)
    }

    pub fn produtos(&self) -> Res<Vec<ProdutoDb>> {
        let mut s = self
            .con
            .prepare(
                "SELECT barcode, nome, medida_valor, medida_unidade, alvo, ativo
                 FROM produtos WHERE removido = 0 ORDER BY ordem, barcode",
            )
            .map_err(erro)?;
        s.query_map([], |r| {
            let valor: Option<f64> = r.get(2)?;
            let un: Option<String> = r.get(3)?;
            Ok(ProdutoDb {
                barcode: r.get(0)?,
                nome: r.get(1)?,
                medida: match (valor, un.as_deref().and_then(unidade_de)) {
                    (Some(valor), Some(unidade)) => Some(Medida { valor, unidade }),
                    _ => None,
                },
                alvo: r.get(4)?,
                ativo: r.get(5)?,
            })
        })
        .map_err(erro)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(erro)
    }

    /// Estado de cada produto (ultimo menor avisado, campanhas conhecidas etc.).
    pub fn estados(&self) -> Res<HashMap<String, EstadoProduto>> {
        let mut s = self
            .con
            .prepare(
                "SELECT barcode, tem_menor, menor, precos, camps, lojas, sumido, aviso_sumido, espera
                 FROM estado_produto",
            )
            .map_err(erro)?;
        let linhas = s
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, bool>(1)?,
                    r.get::<_, Option<i64>>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, u32>(6)?,
                    r.get::<_, bool>(7)?,
                    r.get::<_, u32>(8)?,
                ))
            })
            .map_err(erro)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(erro)?;
        let mut saida = HashMap::new();
        for (bc, tem, menor, precos, camps, lojas, sumido, aviso_sumido, espera) in linhas {
            let precos: HashMap<String, i64> = serde_json::from_str(&precos)
                .map_err(|e| format!("estado de {bc} ilegível: {e}"))?;
            let camps: Vec<String> = serde_json::from_str(&camps)
                .map_err(|e| format!("estado de {bc} ilegível: {e}"))?;
            let lojas: Option<Vec<String>> = match lojas {
                Some(l) => Some(
                    serde_json::from_str(&l)
                        .map_err(|e| format!("estado de {bc} ilegível: {e}"))?,
                ),
                None => None,
            };
            saida.insert(
                bc,
                EstadoProduto {
                    menor: tem.then_some(menor),
                    precos,
                    camps,
                    lojas,
                    sumido,
                    aviso_sumido,
                    espera,
                },
            );
        }
        Ok(saida)
    }

    /// Checagem, resultados, precos, campanhas, avisos e estado: tudo ou nada.
    pub fn gravar_checagem(&mut self, c: &NovaChecagem) -> Res<i64> {
        let t = self.escrita()?;
        let id = gravar_checagem_em(&t, c)?;
        t.commit().map_err(erro)?;
        Ok(id)
    }

    /// Atualiza o external_code das lojas conhecidas.
    pub fn salvar_ext(&mut self, ext: &HashMap<String, String>) -> Res<()> {
        let t = self.escrita()?;
        for (m, e) in ext {
            t.execute(
                "UPDATE lojas SET ext = ?2 WHERE market_id = ?1",
                params![m, e],
            )
            .map_err(erro)?;
        }
        t.commit().map_err(erro)
    }

    pub fn precos_da_checagem(&self, checagem: i64, barcode: &str) -> Res<Vec<PrecoGravar>> {
        let mut s = self
            .con
            .prepare(
                "SELECT market_id, situacao, por, de, por_cmp, estoque, porcao_g, object_id
                 FROM precos WHERE checagem = ?1 AND barcode = ?2 ORDER BY market_id",
            )
            .map_err(erro)?;
        s.query_map(params![checagem, barcode], |r| {
            let sit: String = r.get(1)?;
            Ok(PrecoGravar {
                market_id: r.get(0)?,
                situacao: Situacao::de_texto(&sit),
                por: r.get(2)?,
                de: r.get(3)?,
                por_cmp: r.get(4)?,
                estoque: r.get(5)?,
                porcao_g: r.get(6)?,
                object_id: r.get(7)?,
            })
        })
        .map_err(erro)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(erro)
    }

    pub fn contar(&self, tabela: &str) -> Res<i64> {
        const PERMITIDAS: &[&str] = &[
            "lojas",
            "produtos",
            "checagens",
            "resultados",
            "precos",
            "campanhas",
            "campanhas_checagem",
            "avisos",
            "estado_produto",
            "nomes_loja",
        ];
        if !PERMITIDAS.contains(&tabela) {
            return Err(format!("tabela desconhecida: {tabela}"));
        }
        self.con
            .query_row(&format!("SELECT count(*) FROM {tabela}"), [], |r| r.get(0))
            .map_err(erro)
    }

    /// Por produto cadastrado: dias e checagens com resultado, menor e maior preco.
    pub fn resumo(&self) -> Res<Vec<ResumoProduto>> {
        let mut s = self
            .con
            .prepare(
                "SELECT p.barcode, p.nome,
                        count(DISTINCT substr(c.inicio, 1, 10)), count(r.checagem),
                        min(r.menor), max(r.menor), min(c.inicio), max(c.inicio)
                 FROM produtos p
                 LEFT JOIN resultados r ON r.barcode = p.barcode
                 LEFT JOIN checagens c ON c.id = r.checagem
                 GROUP BY p.barcode ORDER BY p.ordem, p.barcode",
            )
            .map_err(erro)?;
        s.query_map([], |r| {
            Ok(ResumoProduto {
                barcode: r.get(0)?,
                nome: r.get(1)?,
                dias: r.get(2)?,
                checagens: r.get(3)?,
                menor: r.get(4)?,
                maior: r.get(5)?,
                primeiro: r.get(6)?,
                ultimo: r.get(7)?,
            })
        })
        .map_err(erro)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(erro)
    }

    pub fn salvar_foto(&self, barcode: &str, url: &str) -> Res<()> {
        self.con
            .execute(
                "UPDATE produtos SET foto = ?2 WHERE barcode = ?1",
                params![barcode, url],
            )
            .map(|_| ())
            .map_err(erro)
    }

    /// Pontos do produto a partir de `desde` (texto comparavel com o inicio da checagem).
    pub fn serie(&self, barcode: &str, desde: &str) -> Res<Vec<PontoSerie>> {
        let mut s = self
            .con
            .prepare(
                "SELECT c.id, c.inicio, r.menor, r.de, r.marcas FROM resultados r
                 JOIN checagens c ON c.id = r.checagem
                 WHERE r.barcode = ?1 AND c.inicio >= ?2 AND r.motivo != 'sem_dados'
                 ORDER BY c.inicio, c.id",
            )
            .map_err(erro)?;
        s.query_map(params![barcode, desde], |r| {
            Ok(PontoSerie {
                checagem: r.get(0)?,
                quando: r.get(1)?,
                menor: r.get(2)?,
                de: r.get(3)?,
                marcas: r.get(4)?,
            })
        })
        .map_err(erro)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(erro)
    }

    /// Precos por loja de um produto numa checagem (None = a ultima com resultado).
    /// So entram lojas com o produto a venda (situacao ok e preco); do menor para o
    /// maior. `anterior` e o preco da mesma loja na checagem anterior do produto.
    pub fn precos_lojas(&self, barcode: &str, checagem: Option<i64>) -> Res<Option<PrecosLojas>> {
        let alvo: Option<(i64, String)> = self
            .con
            .query_row(
                "SELECT c.id, c.inicio FROM resultados r JOIN checagens c ON c.id = r.checagem
                 WHERE r.barcode = ?1 AND r.motivo != 'sem_dados'
                   AND (?2 IS NULL OR c.id = ?2)
                 ORDER BY c.inicio DESC, c.id DESC LIMIT 1",
                params![barcode, checagem],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(erro)?;
        let Some((id, quando)) = alvo else {
            return Ok(None);
        };
        let anterior: Option<i64> = self
            .con
            .query_row(
                "SELECT c.id FROM resultados r JOIN checagens c ON c.id = r.checagem
                 WHERE r.barcode = ?1 AND r.motivo != 'sem_dados'
                   AND (c.inicio < ?2 OR (c.inicio = ?2 AND c.id < ?3))
                 ORDER BY c.inicio DESC, c.id DESC LIMIT 1",
                params![barcode, quando, id],
                |r| r.get(0),
            )
            .optional()
            .map_err(erro)?;
        let mut s = self
            .con
            .prepare(
                "SELECT p.market_id, COALESCE(l.nome, p.market_id), p.por, p.de, p.estoque,
                        (SELECT a.por FROM precos a WHERE a.checagem = ?3 AND a.barcode = p.barcode
                           AND a.market_id = p.market_id AND a.situacao = 'ok')
                 FROM precos p LEFT JOIN lojas l ON l.market_id = p.market_id
                 WHERE p.checagem = ?1 AND p.barcode = ?2 AND p.situacao = 'ok'
                   AND p.por IS NOT NULL
                 ORDER BY p.por, COALESCE(l.nome, p.market_id)",
            )
            .map_err(erro)?;
        let linhas = s
            .query_map(params![id, barcode, anterior], |r| {
                Ok(PrecoLoja {
                    market_id: r.get(0)?,
                    nome: r.get(1)?,
                    por: r.get(2)?,
                    de: r.get(3)?,
                    estoque: r.get(4)?,
                    anterior: r.get(5)?,
                })
            })
            .map_err(erro)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(erro)?;
        Ok(Some(PrecosLojas {
            checagem: id,
            quando,
            linhas,
        }))
    }

    /// Produtos ativos com o menor preco da ultima checagem e a serie desde `desde`.
    pub fn vitrine(&self, desde: &str) -> Res<Vec<Cartao>> {
        let nomes: HashMap<String, String> = self
            .lojas()?
            .into_iter()
            .map(|l| (l.market_id, l.nome))
            .collect();
        let estados = self.estados()?;
        let mut fotos = self
            .con
            .prepare("SELECT barcode, foto FROM produtos")
            .map_err(erro)?;
        let fotos: HashMap<String, Option<String>> = fotos
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(erro)?
            .collect::<Result<_, _>>()
            .map_err(erro)?;
        let mut saida = Vec::new();
        for p in self.produtos()?.into_iter().filter(|p| p.ativo) {
            let ultimo: Option<(i64, String, Option<i64>, Option<i64>)> = self
                .con
                .query_row(
                    "SELECT c.id, c.inicio, r.menor, r.de FROM resultados r
                     JOIN checagens c ON c.id = r.checagem
                     WHERE r.barcode = ?1 AND r.motivo != 'sem_dados'
                     ORDER BY c.inicio DESC, c.id DESC LIMIT 1",
                    [&p.barcode],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()
                .map_err(erro)?;
            let (quando, menor, de, mut lojas, mut granel, mut campanhas) =
                (None, None, None, Vec::new(), false, Vec::new());
            let (quando, menor, de) = match ultimo {
                Some((id, q, m, d)) => {
                    for pr in self.precos_da_checagem(id, &p.barcode)? {
                        if m.is_some() && pr.situacao == Some(Situacao::Ok) && pr.por_cmp == m {
                            if pr.por.is_some() && pr.por != pr.por_cmp {
                                granel = true;
                            }
                            lojas.push(nomes.get(&pr.market_id).cloned().unwrap_or(pr.market_id));
                        }
                    }
                    let mut s = self
                        .con
                        .prepare(
                            "SELECT DISTINCT c.titulo FROM campanhas_checagem cc
                             JOIN campanhas c ON c.id = cc.campanha AND c.market_id = cc.market_id
                             WHERE cc.checagem = ?1 AND cc.barcode = ?2 ORDER BY c.titulo",
                        )
                        .map_err(erro)?;
                    campanhas = s
                        .query_map(params![id, p.barcode], |r| r.get(0))
                        .map_err(erro)?
                        .collect::<Result<Vec<String>, _>>()
                        .map_err(erro)?;
                    (Some(q), m, d)
                }
                None => (quando, menor, de),
            };
            let serie = self.serie(&p.barcode, desde)?;
            saida.push(Cartao {
                foto: fotos.get(&p.barcode).cloned().flatten(),
                avisado: estados.get(&p.barcode).and_then(|e| e.menor.flatten()),
                barcode: p.barcode,
                nome: p.nome,
                medida: p.medida,
                alvo: p.alvo,
                quando,
                menor,
                de,
                granel,
                lojas,
                campanhas,
                serie,
            });
        }
        Ok(saida)
    }

    /// Produtos nao removidos, na ordem, com intervalo proprio e numero de checagens.
    pub fn produtos_gerenciar(&self) -> Res<Vec<ProdutoGerenciar>> {
        let todos = self.produtos()?;
        let mut s = self
            .con
            .prepare(
                "SELECT p.barcode, p.intervalo_min, p.foto, p.removido,
                        (SELECT count(*) FROM resultados r WHERE r.barcode = p.barcode)
                 FROM produtos p",
            )
            .map_err(erro)?;
        let extra: HashMap<String, (Option<i64>, Option<String>, bool, i64)> = s
            .query_map([], |r| {
                Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
            })
            .map_err(erro)?
            .collect::<Result<_, _>>()
            .map_err(erro)?;
        Ok(todos
            .into_iter()
            .filter_map(|p| {
                let (intervalo_min, foto, removido, checagens) = extra
                    .get(&p.barcode)
                    .cloned()
                    .unwrap_or((None, None, false, 0));
                (!removido).then_some(ProdutoGerenciar {
                    produto: p,
                    intervalo_min,
                    foto,
                    checagens,
                })
            })
            .collect())
    }

    /// Novo produto no fim da lista. Produto removido sem apagar o historico volta.
    pub fn adicionar_produto(&mut self, p: &ProdutoDb, foto: Option<&str>) -> Res<()> {
        if !nucleo::valores::codigo_valido(&p.barcode) {
            return Err(format!("código de barras inválido: {}", p.barcode));
        }
        let t = self.escrita()?;
        let existe: Option<bool> = t
            .query_row(
                "SELECT removido FROM produtos WHERE barcode = ?1",
                [&p.barcode],
                |r| r.get(0),
            )
            .optional()
            .map_err(erro)?;
        if existe == Some(false) {
            return Err(format!("{} já está na lista", p.nome));
        }
        let ordem: i64 = t
            .query_row(
                "SELECT coalesce(max(ordem), -1) + 1 FROM produtos",
                [],
                |r| r.get(0),
            )
            .map_err(erro)?;
        t.execute(
            "INSERT INTO produtos (barcode, nome, medida_valor, medida_unidade, alvo, ativo, ordem, foto)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(barcode) DO UPDATE SET nome = excluded.nome,
                medida_valor = excluded.medida_valor, medida_unidade = excluded.medida_unidade,
                alvo = excluded.alvo, ativo = excluded.ativo, ordem = excluded.ordem,
                foto = coalesce(excluded.foto, produtos.foto), removido = 0",
            params![
                p.barcode,
                p.nome,
                p.medida.map(|m| m.valor),
                p.medida.map(|m| unidade_texto(m.unidade)),
                p.alvo,
                p.ativo,
                ordem,
                foto
            ],
        )
        .map_err(erro)?;
        t.commit().map_err(erro)
    }

    /// Nome, medida, alvo, ativo e intervalo proprio (minutos; None = o geral).
    pub fn editar_produto(&mut self, p: &ProdutoDb, intervalo_min: Option<i64>) -> Res<()> {
        let n = self
            .con
            .execute(
                "UPDATE produtos SET nome = ?2, medida_valor = ?3, medida_unidade = ?4, alvo = ?5,
                    ativo = ?6, intervalo_min = ?7
                 WHERE barcode = ?1 AND removido = 0",
                params![
                    p.barcode,
                    p.nome,
                    p.medida.map(|m| m.valor),
                    p.medida.map(|m| unidade_texto(m.unidade)),
                    p.alvo,
                    p.ativo,
                    intervalo_min
                ],
            )
            .map_err(erro)?;
        if n == 0 {
            return Err(format!("produto {} não encontrado", p.barcode));
        }
        Ok(())
    }

    /// Troca a posicao do produto com o vizinho (delta -1 sobe, +1 desce).
    pub fn mover_produto(&mut self, barcode: &str, delta: i64) -> Res<()> {
        let mut ordem: Vec<String> = self
            .produtos_gerenciar()?
            .into_iter()
            .map(|p| p.produto.barcode)
            .collect();
        let Some(i) = ordem.iter().position(|b| b == barcode) else {
            return Ok(());
        };
        let j = i as i64 + delta;
        if j < 0 || j >= ordem.len() as i64 {
            return Ok(());
        }
        ordem.swap(i, j as usize);
        let t = self.escrita()?;
        for (k, b) in ordem.iter().enumerate() {
            t.execute(
                "UPDATE produtos SET ordem = ?2 WHERE barcode = ?1",
                params![b, k as i64],
            )
            .map_err(erro)?;
        }
        t.commit().map_err(erro)
    }

    /// Remove o produto da lista. Com `apagar_historico`, apaga checagens, precos, campanhas,
    /// avisos e estado dele; sem, o historico fica (e volta se o produto for adicionado de novo).
    pub fn remover_produto(&mut self, barcode: &str, apagar_historico: bool) -> Res<()> {
        if apagar_historico {
            self.copia_de_seguranca("antes-de-apagar")?;
        }
        let t = self.escrita()?;
        if apagar_historico {
            for sql in [
                "DELETE FROM precos WHERE barcode = ?1",
                "DELETE FROM campanhas_checagem WHERE barcode = ?1",
                "DELETE FROM avisos WHERE barcode = ?1",
                "DELETE FROM resultados WHERE barcode = ?1",
                "DELETE FROM estado_produto WHERE barcode = ?1",
                "DELETE FROM produtos WHERE barcode = ?1",
            ] {
                t.execute(sql, [barcode]).map_err(erro)?;
            }
            // checagens que ficaram vazias
            t.execute(
                "DELETE FROM checagens WHERE id NOT IN (SELECT checagem FROM resultados)",
                [],
            )
            .map_err(erro)?;
        } else {
            t.execute(
                "UPDATE produtos SET removido = 1, ativo = 0 WHERE barcode = ?1",
                [barcode],
            )
            .map_err(erro)?;
        }
        t.commit().map_err(erro)
    }

    pub fn lojas_gerenciar(&self) -> Res<Vec<LojaGerenciar>> {
        let lojas = self.lojas()?;
        let mut s = self
            .con
            .prepare("SELECT market_id, disponivel, distancia FROM lojas")
            .map_err(erro)?;
        let extra: HashMap<String, (bool, Option<f64>)> = s
            .query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))
            .map_err(erro)?
            .collect::<Result<_, _>>()
            .map_err(erro)?;
        Ok(lojas
            .into_iter()
            .map(|l| {
                let (disponivel, distancia) =
                    extra.get(&l.market_id).copied().unwrap_or((true, None));
                LojaGerenciar {
                    loja: l,
                    disponivel,
                    distancia,
                }
            })
            .collect())
    }

    /// Grava as lojas escolhidas (na ordem) e marca as que a API nao trouxe como
    /// indisponiveis; nenhuma loja e apagada.
    pub fn salvar_lojas_api(
        &mut self,
        escolhidas: &[LojaGerenciar],
        ids_api: &[String],
    ) -> Res<()> {
        let t = self.escrita()?;
        let lojas: Vec<LojaDb> = escolhidas.iter().map(|l| l.loja.clone()).collect();
        salvar_lojas_em(&t, &lojas)?;
        if !ids_api.is_empty() {
            let mut s = t.prepare("SELECT market_id FROM lojas").map_err(erro)?;
            let todas: Vec<String> = s
                .query_map([], |r| r.get(0))
                .map_err(erro)?
                .collect::<Result<_, _>>()
                .map_err(erro)?;
            drop(s);
            for m in todas {
                t.execute(
                    "UPDATE lojas SET disponivel = ?2 WHERE market_id = ?1",
                    params![m, ids_api.contains(&m)],
                )
                .map_err(erro)?;
            }
        }
        // a lista da tela ja sabe quem entrega no CEP principal (lojas de outro CEP ou
        // adicionadas pelo link ficam como "nao entrega")
        for l in escolhidas {
            t.execute(
                "UPDATE lojas SET distancia = ?2, disponivel = ?3 WHERE market_id = ?1",
                params![l.loja.market_id, l.distancia, l.disponivel],
            )
            .map_err(erro)?;
        }
        t.commit().map_err(erro)
    }

    pub fn avisos(&self, so_nao_lidos: bool, limite: i64) -> Res<Vec<AvisoDb>> {
        let mut s = self
            .con
            .prepare(
                "SELECT a.id, a.barcode, coalesce(p.nome, a.barcode), a.quando, a.tipo, a.anterior,
                        a.novo, a.texto, a.lido
                 FROM avisos a LEFT JOIN produtos p ON p.barcode = a.barcode
                 WHERE (?1 = 0 OR a.lido = 0) ORDER BY a.id DESC LIMIT ?2",
            )
            .map_err(erro)?;
        s.query_map(params![so_nao_lidos, limite], ler_aviso)
            .map_err(erro)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(erro)
    }

    pub fn nao_lidos(&self) -> Res<i64> {
        self.con
            .query_row("SELECT count(*) FROM avisos WHERE lido = 0", [], |r| {
                r.get(0)
            })
            .map_err(erro)
    }

    /// Marca um aviso (Some(id)) ou todos (None) como lidos.
    pub fn marcar_lido(&self, id: Option<i64>) -> Res<()> {
        match id {
            Some(id) => self
                .con
                .execute("UPDATE avisos SET lido = 1 WHERE id = ?1", [id]),
            None => self
                .con
                .execute("UPDATE avisos SET lido = 1 WHERE lido = 0", []),
        }
        .map(|_| ())
        .map_err(erro)
    }

    /// Fim da ultima checagem de cada produto (RFC 3339).
    pub fn ultimas_checagens(&self) -> Res<HashMap<String, String>> {
        let mut s = self
            .con
            .prepare(
                "SELECT r.barcode, max(c.fim) FROM resultados r
                 JOIN checagens c ON c.id = r.checagem
                 WHERE r.motivo != 'sem_dados' GROUP BY r.barcode",
            )
            .map_err(erro)?;
        s.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(erro)?
            .collect::<Result<_, _>>()
            .map_err(erro)
    }

    /// Avisos ainda nao mostrados no Windows (nem lidos), mais antigos primeiro.
    pub fn avisos_pendentes(&self) -> Res<Vec<AvisoDb>> {
        let mut s = self
            .con
            .prepare(
                "SELECT a.id, a.barcode, coalesce(p.nome, a.barcode), a.quando, a.tipo, a.anterior,
                        a.novo, a.texto, a.lido
                 FROM avisos a LEFT JOIN produtos p ON p.barcode = a.barcode
                 WHERE a.lido = 0 AND a.notificado = 0 ORDER BY a.id",
            )
            .map_err(erro)?;
        s.query_map([], ler_aviso)
            .map_err(erro)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(erro)
    }

    /// Marca avisos como mostrados no Windows (uma transacao); None = todos.
    pub fn marcar_notificados(&mut self, ids: Option<&[i64]>) -> Res<()> {
        let t = self.escrita()?;
        match ids {
            None => {
                t.execute("UPDATE avisos SET notificado = 1 WHERE notificado = 0", [])
                    .map_err(erro)?;
            }
            Some(ids) => {
                let mut s = t
                    .prepare("UPDATE avisos SET notificado = 1 WHERE id = ?1")
                    .map_err(erro)?;
                for id in ids {
                    s.execute([id]).map_err(erro)?;
                }
            }
        }
        t.commit().map_err(erro)
    }

    pub(crate) fn escrita(&mut self) -> Res<Transaction<'_>> {
        self.con
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(erro)
    }
}

/// Linha de aviso nas colunas id, barcode, nome, quando, tipo, anterior, novo, texto, lido.
fn ler_aviso(r: &rusqlite::Row<'_>) -> rusqlite::Result<AvisoDb> {
    Ok(AvisoDb {
        id: r.get(0)?,
        barcode: r.get(1)?,
        nome: r.get(2)?,
        quando: r.get(3)?,
        tipo: r.get(4)?,
        anterior: r.get(5)?,
        novo: r.get(6)?,
        texto: r.get(7)?,
        lido: r.get(8)?,
    })
}

pub(crate) fn meta_em(t: &Connection, chave: &str) -> Res<Option<String>> {
    t.query_row("SELECT valor FROM meta WHERE chave = ?1", [chave], |r| {
        r.get(0)
    })
    .optional()
    .map_err(erro)
}

pub(crate) fn gravar_meta_em(t: &Connection, chave: &str, valor: &str) -> Res<()> {
    t.execute(
        "INSERT INTO meta (chave, valor) VALUES (?1, ?2)
         ON CONFLICT(chave) DO UPDATE SET valor = excluded.valor",
        params![chave, valor],
    )
    .map(|_| ())
    .map_err(erro)
}

pub(crate) fn salvar_lojas_em(t: &Connection, lojas: &[LojaDb]) -> Res<()> {
    for (i, l) in lojas.iter().enumerate() {
        let antigo: Option<String> = t
            .query_row(
                "SELECT nome FROM lojas WHERE market_id = ?1",
                [&l.market_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(erro)?;
        if let Some(a) = antigo.filter(|a| a != &l.nome) {
            t.execute(
                "INSERT OR IGNORE INTO nomes_loja (market_id, nome) VALUES (?1, ?2)",
                params![l.market_id, a],
            )
            .map_err(erro)?;
        }
        t.execute(
            "INSERT INTO lojas (market_id, nome, ativa, ordem, ext) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(market_id) DO UPDATE SET nome = excluded.nome, ativa = excluded.ativa,
                ordem = excluded.ordem, ext = coalesce(excluded.ext, lojas.ext)",
            params![l.market_id, l.nome, l.ativa, i as i64, l.ext],
        )
        .map_err(erro)?;
    }
    Ok(())
}

pub(crate) fn salvar_produtos_em(t: &Connection, produtos: &[ProdutoDb]) -> Res<()> {
    for (i, p) in produtos.iter().enumerate() {
        t.execute(
            "INSERT INTO produtos (barcode, nome, medida_valor, medida_unidade, alvo, ativo, ordem)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(barcode) DO UPDATE SET nome = excluded.nome,
                medida_valor = excluded.medida_valor, medida_unidade = excluded.medida_unidade,
                alvo = excluded.alvo, ativo = excluded.ativo, ordem = excluded.ordem",
            params![
                p.barcode,
                p.nome,
                p.medida.map(|m| m.valor),
                p.medida.map(|m| unidade_texto(m.unidade)),
                p.alvo,
                p.ativo,
                i as i64
            ],
        )
        .map_err(erro)?;
    }
    Ok(())
}

pub(crate) fn salvar_estado_em(t: &Connection, bc: &str, e: &EstadoProduto) -> Res<()> {
    let precos = serde_json::to_string(&e.precos).map_err(|e| e.to_string())?;
    let camps = serde_json::to_string(&e.camps).map_err(|e| e.to_string())?;
    let lojas = match &e.lojas {
        Some(l) => Some(serde_json::to_string(l).map_err(|e| e.to_string())?),
        None => None,
    };
    t.execute(
        "INSERT OR REPLACE INTO estado_produto
         (barcode, tem_menor, menor, precos, camps, lojas, sumido, aviso_sumido, espera)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            bc,
            e.menor.is_some(),
            e.menor.flatten(),
            precos,
            camps,
            lojas,
            e.sumido,
            e.aviso_sumido,
            e.espera
        ],
    )
    .map(|_| ())
    .map_err(erro)
}

pub(crate) fn gravar_checagem_em(t: &Connection, c: &NovaChecagem) -> Res<i64> {
    t.execute(
        "INSERT INTO checagens (inicio, fim, origem, modo, pedidos, repetidos, erros)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            c.inicio,
            c.fim,
            c.origem.texto(),
            c.modo,
            c.pedidos,
            c.repetidos,
            c.erros
        ],
    )
    .map_err(erro)?;
    let id = t.last_insert_rowid();
    for r in &c.resultados {
        t.execute(
            "INSERT INTO resultados (checagem, barcode, menor, de, por_unidade, motivo, marcas)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                id,
                r.barcode,
                r.menor,
                r.de,
                r.por_unidade,
                r.motivo,
                r.marcas
            ],
        )
        .map_err(erro)?;
        for p in &r.precos {
            let sit = p
                .situacao
                .ok_or_else(|| format!("preço sem situação ({} / {})", r.barcode, p.market_id))?;
            t.execute(
                "INSERT INTO precos (checagem, barcode, market_id, situacao, por, de, por_cmp,
                    estoque, porcao_g, object_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    id,
                    r.barcode,
                    p.market_id,
                    sit.texto(),
                    p.por,
                    p.de,
                    p.por_cmp,
                    p.estoque,
                    p.porcao_g,
                    p.object_id
                ],
            )
            .map_err(erro)?;
        }
        for cp in &r.campanhas {
            t.execute(
                "INSERT INTO campanhas (id, market_id, titulo, inicio, fim) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(id, market_id) DO UPDATE SET titulo = excluded.titulo,
                    inicio = coalesce(excluded.inicio, campanhas.inicio),
                    fim = coalesce(excluded.fim, campanhas.fim)",
                params![cp.id, cp.market_id, cp.titulo, cp.inicio, cp.fim],
            )
            .map_err(erro)?;
            t.execute(
                "INSERT OR IGNORE INTO campanhas_checagem (checagem, barcode, campanha, market_id)
                 VALUES (?1, ?2, ?3, ?4)",
                params![id, r.barcode, cp.id, cp.market_id],
            )
            .map_err(erro)?;
        }
        for a in &r.avisos {
            t.execute(
                "INSERT INTO avisos (checagem, barcode, quando, tipo, anterior, novo, texto)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![id, r.barcode, c.fim, a.tipo, a.anterior, a.novo, a.texto],
            )
            .map_err(erro)?;
        }
        if let Some(e) = &r.estado {
            salvar_estado_em(t, &r.barcode, e)?;
        }
    }
    Ok(id)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn loja(id: &str, nome: &str) -> LojaDb {
        LojaDb {
            market_id: id.into(),
            nome: nome.into(),
            ativa: true,
            ext: None,
        }
    }

    fn produto(bc: &str, nome: &str) -> ProdutoDb {
        ProdutoDb {
            barcode: bc.into(),
            nome: nome.into(),
            medida: Some(Medida {
                valor: 1.6,
                unidade: Unidade::Kg,
            }),
            alvo: Some(1049),
            ativo: true,
        }
    }

    fn checagem(resultados: Vec<ResultadoGravar>) -> NovaChecagem {
        NovaChecagem {
            inicio: "2026-12-16T08:00:00-03:00".into(),
            fim: "2026-12-16T08:00:03-03:00".into(),
            origem: Origem::Manual,
            modo: "agrupado".into(),
            pedidos: 1,
            repetidos: 0,
            erros: 0,
            resultados,
        }
    }

    #[test]
    fn migracao_cria_esquema_e_e_idempotente() {
        let pasta = std::env::temp_dir().join(format!("dados-mig-{}", std::process::id()));
        let arq = pasta.join("sub").join("m.db");
        let b = Banco::abrir(&arq).expect("abre");
        assert_eq!(b.versao().expect("versao"), MIGRACOES.len());
        drop(b);
        let b = Banco::abrir(&arq).expect("reabre");
        assert_eq!(b.versao().expect("versao"), MIGRACOES.len());
        drop(b);
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn esquema_mais_novo_recusa() {
        let pasta = std::env::temp_dir().join(format!("dados-novo-{}", std::process::id()));
        let arq = pasta.join("n.db");
        let b = Banco::abrir(&arq).expect("abre");
        b.gravar_meta("versao", "99").expect("meta");
        drop(b);
        let e = Banco::abrir(&arq).expect_err("recusa");
        assert!(e.contains("versão mais nova"), "{e}");
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn lojas_ida_e_volta_com_nome_anterior() {
        let mut b = Banco::em_memoria().expect("banco");
        b.salvar_lojas(&[loja("b", "Loja B"), loja("a", "Loja A")])
            .expect("grava");
        b.salvar_lojas(&[loja("b", "Loja B nova"), loja("a", "Loja A")])
            .expect("regrava");
        let l = b.lojas().expect("le");
        assert_eq!(
            l.iter().map(|x| x.nome.as_str()).collect::<Vec<_>>(),
            ["Loja B nova", "Loja A"]
        );
        assert_eq!(b.nomes_anteriores("b").expect("nomes"), ["Loja B"]);
    }

    #[test]
    fn produtos_ida_e_volta_com_zeros_a_esquerda() {
        let mut b = Banco::em_memoria().expect("banco");
        b.salvar_produtos(&[produto("0000000008183", "Salmão")])
            .expect("grava");
        let p = b.produtos().expect("le");
        assert_eq!(p, vec![produto("0000000008183", "Salmão")]);
    }

    #[test]
    fn local_ida_e_volta() {
        let b = Banco::em_memoria().expect("banco");
        assert_eq!(b.local().expect("le"), None);
        let l = Local {
            latitude: -1.5,
            longitude: -40.25,
            codigo_ibge: "123".into(),
        };
        b.salvar_local(&l).expect("grava");
        assert_eq!(b.local().expect("le"), Some(l));
    }

    #[test]
    fn checagem_grava_situacoes_distintas_avisos_e_estado() {
        let mut b = Banco::em_memoria().expect("banco");
        let sit = |m: &str, s| PrecoGravar {
            market_id: m.into(),
            situacao: Some(s),
            ..PrecoGravar::default()
        };
        let mut ok = sit("a", Situacao::Ok);
        ok.por = Some(1099);
        ok.por_cmp = Some(550);
        let estado = EstadoProduto {
            menor: Some(Some(550)),
            camps: vec!["c1".into()],
            lojas: Some(vec!["a".into(), "b".into()]),
            ..EstadoProduto::default()
        };
        let id = b
            .gravar_checagem(&checagem(vec![ResultadoGravar {
                barcode: "789".into(),
                menor: Some(550),
                motivo: "novo".into(),
                precos: vec![
                    ok.clone(),
                    sit("b", Situacao::SemEstoque),
                    sit("c", Situacao::SemProduto),
                    sit("d", Situacao::SemResposta),
                ],
                campanhas: vec![CampanhaGravar {
                    id: "c1".into(),
                    market_id: "a".into(),
                    titulo: "Leve 6".into(),
                    inicio: None,
                    fim: None,
                }],
                avisos: vec![AvisoGravar {
                    tipo: "preco".into(),
                    anterior: None,
                    novo: Some(550),
                    texto: "R$ 5,50".into(),
                }],
                estado: Some(estado.clone()),
                ..ResultadoGravar::default()
            }]))
            .expect("grava");
        let p = b.precos_da_checagem(id, "789").expect("precos");
        assert_eq!(
            p.iter().map(|x| x.situacao).collect::<Vec<_>>(),
            [
                Some(Situacao::Ok),
                Some(Situacao::SemEstoque),
                Some(Situacao::SemProduto),
                Some(Situacao::SemResposta)
            ]
        );
        assert_eq!(p[0], ok);
        assert_eq!(b.contar("avisos").expect("avisos"), 1);
        assert_eq!(b.contar("campanhas_checagem").expect("camps"), 1);
        assert_eq!(b.estados().expect("estado").get("789"), Some(&estado));
    }

    #[test]
    fn estado_sumido_avisado_e_diferente_de_sem_estado() {
        let mut b = Banco::em_memoria().expect("banco");
        let sumido = EstadoProduto {
            menor: Some(None),
            aviso_sumido: true,
            sumido: 3,
            ..EstadoProduto::default()
        };
        b.gravar_checagem(&checagem(vec![ResultadoGravar {
            barcode: "1".into(),
            motivo: "aviso_sumido".into(),
            estado: Some(sumido.clone()),
            ..ResultadoGravar::default()
        }]))
        .expect("grava");
        assert_eq!(b.estados().expect("le").get("1"), Some(&sumido));
    }

    #[test]
    fn falha_no_meio_nao_grava_nada() {
        let mut b = Banco::em_memoria().expect("banco");
        let ruim = PrecoGravar {
            market_id: "a".into(),
            situacao: None,
            ..PrecoGravar::default()
        };
        let e = b
            .gravar_checagem(&checagem(vec![
                ResultadoGravar {
                    barcode: "1".into(),
                    motivo: "novo".into(),
                    estado: Some(EstadoProduto::default()),
                    ..ResultadoGravar::default()
                },
                ResultadoGravar {
                    barcode: "2".into(),
                    motivo: "novo".into(),
                    precos: vec![ruim],
                    ..ResultadoGravar::default()
                },
            ]))
            .expect_err("falha");
        assert!(e.contains("sem situação"), "{e}");
        for t in ["checagens", "resultados", "estado_produto"] {
            assert_eq!(b.contar(t).expect("conta"), 0, "{t}");
        }
    }

    #[test]
    fn wal_e_copia_antes_de_migrar_e_de_apagar() {
        let pasta = std::env::temp_dir().join(format!("dados-copia-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        let arq = pasta.join("c.db");
        {
            let b = Banco::abrir(&arq).expect("novo");
            let modo: String = b
                .con
                .query_row("PRAGMA journal_mode", [], |r| r.get(0))
                .expect("modo");
            assert_eq!(modo, "wal");
            // banco novo: nada a copiar
            assert!(!pasta.join("copias").exists());
        }
        // banco no esquema 1, como um app antigo deixaria
        let _ = std::fs::remove_file(&arq);
        {
            let c = Connection::open(&arq).expect("antigo");
            c.execute_batch(MIGRACOES[0]).expect("esquema 1");
            c.execute_batch(
                "CREATE TABLE IF NOT EXISTS meta (chave TEXT PRIMARY KEY, valor TEXT);
                 INSERT INTO meta VALUES ('versao', '1');",
            )
            .expect("meta");
        }
        let b = Banco::abrir(&arq).expect("migra");
        assert_eq!(b.versao().expect("v"), MIGRACOES.len());
        let copias = || -> Vec<String> {
            std::fs::read_dir(pasta.join("copias"))
                .map(|l| {
                    l.flatten()
                        .map(|e| e.file_name().to_string_lossy().to_string())
                        .collect()
                })
                .unwrap_or_default()
        };
        assert_eq!(copias().len(), 1, "copia antes da migracao");
        // a copia abre e tem o esquema antigo
        let c = Connection::open(pasta.join("copias").join(&copias()[0])).expect("copia");
        let v: String = c
            .query_row("SELECT valor FROM meta WHERE chave = 'versao'", [], |r| {
                r.get(0)
            })
            .expect("v");
        assert_eq!(v, "1");
        drop(c);
        // reabrir sem migracao pendente nao copia de novo
        drop(Banco::abrir(&arq).expect("reabre"));
        assert_eq!(copias().len(), 1);
        // apagar historico copia; guarda so as 3 mais novas por motivo
        let mut b = b;
        for _ in 0..5 {
            b.remover_produto("x", true).expect("remove");
            std::thread::sleep(Duration::from_millis(3));
        }
        let apagar = copias()
            .iter()
            .filter(|n| n.contains("antes-de-apagar"))
            .count();
        assert_eq!(apagar, COPIAS_MANTIDAS);
        // remover sem apagar historico nao copia
        b.remover_produto("y", false).expect("remove");
        assert_eq!(copias().len(), 1 + COPIAS_MANTIDAS);
        drop(b);
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn banco_em_uso_da_erro_claro() {
        let pasta = std::env::temp_dir().join(format!("dados-uso-{}", std::process::id()));
        let arq = pasta.join("u.db");
        let mut a = Banco::abrir(&arq).expect("a");
        let mut b = Banco::abrir(&arq).expect("b");
        b.con
            .busy_timeout(Duration::from_millis(50))
            .expect("timeout");
        let t = a.escrita().expect("trava");
        let e = b.gravar_checagem(&checagem(vec![])).expect_err("em uso");
        assert!(e.contains("banco em uso"), "{e}");
        drop(t);
        drop(a);
        drop(b);
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn vitrine_com_menor_lojas_campanha_e_serie() {
        let mut b = Banco::em_memoria().expect("banco");
        b.salvar_lojas(&[loja("a", "Loja A"), loja("b", "Loja B")])
            .expect("lojas");
        b.salvar_produtos(&[produto("1", "Salmão"), produto("2", "Nunca checado")])
            .expect("produtos");
        b.salvar_foto("1", "https://x/f.jpg").expect("foto");
        let ok = |m: &str, por: i64, cmp: i64| PrecoGravar {
            market_id: m.into(),
            situacao: Some(Situacao::Ok),
            por: Some(por),
            por_cmp: Some(cmp),
            ..PrecoGravar::default()
        };
        for (dia, menor) in [("2026-12-15", 11000), ("2026-12-16", 10989)] {
            let mut c = checagem(vec![ResultadoGravar {
                barcode: "1".into(),
                menor: Some(menor),
                de: Some(20000),
                motivo: "igual".into(),
                precos: vec![ok("a", 17582, menor), ok("b", 17582, menor + 1)],
                campanhas: vec![CampanhaGravar {
                    id: "c".into(),
                    market_id: "a".into(),
                    titulo: "Leve 2".into(),
                    inicio: None,
                    fim: None,
                }],
                estado: Some(EstadoProduto {
                    menor: Some(Some(11000)),
                    ..EstadoProduto::default()
                }),
                ..ResultadoGravar::default()
            }]);
            c.inicio = format!("{dia}T08:00:00-03:00");
            b.gravar_checagem(&c).expect("grava");
        }
        let v = b.vitrine("2026-12-16").expect("vitrine");
        assert_eq!(v.len(), 2);
        let c = &v[0];
        assert_eq!(
            (c.menor, c.de, c.avisado),
            (Some(10989), Some(20000), Some(11000))
        );
        assert!(c.granel);
        assert_eq!(c.lojas, ["Loja A"]);
        assert_eq!(c.campanhas, ["Leve 2"]);
        assert_eq!(c.foto.as_deref(), Some("https://x/f.jpg"));
        assert_eq!(c.serie.len(), 1, "so desde 16/12");
        assert_eq!((v[1].quando.clone(), v[1].menor), (None, None));
    }

    #[test]
    fn gerenciar_produtos_adicionar_editar_mover_remover() {
        let mut b = Banco::em_memoria().expect("banco");
        b.adicionar_produto(&produto("1", "A"), Some("https://f/1.png"))
            .expect("a");
        b.adicionar_produto(&produto("2", "B"), None).expect("b");
        assert!(
            b.adicionar_produto(&produto("1", "A"), None)
                .unwrap_err()
                .contains("já está")
        );
        let mut e = produto("2", "B novo");
        e.alvo = Some(350);
        b.editar_produto(&e, Some(60)).expect("edita");
        b.mover_produto("2", -1).expect("move");
        let g = b.produtos_gerenciar().expect("lista");
        assert_eq!(
            g.iter()
                .map(|p| p.produto.nome.as_str())
                .collect::<Vec<_>>(),
            ["B novo", "A"]
        );
        assert_eq!(
            (g[0].intervalo_min, g[0].produto.alvo),
            (Some(60), Some(350))
        );
        assert_eq!(g[1].foto.as_deref(), Some("https://f/1.png"));
        // remover sem apagar: some da lista, historico fica, e volta ao adicionar
        b.gravar_checagem(&checagem(vec![ResultadoGravar {
            barcode: "1".into(),
            menor: Some(100),
            motivo: "novo".into(),
            ..ResultadoGravar::default()
        }]))
        .expect("checa");
        b.remover_produto("1", false).expect("remove");
        assert_eq!(b.produtos_gerenciar().expect("lista").len(), 1);
        assert_eq!(b.produtos().expect("p").len(), 1);
        assert_eq!(b.contar("resultados").expect("r"), 1);
        b.adicionar_produto(&produto("1", "A"), None)
            .expect("volta");
        assert_eq!(b.produtos_gerenciar().expect("lista")[1].checagens, 1);
        // remover apagando o historico
        b.remover_produto("1", true).expect("apaga");
        assert_eq!(b.contar("resultados").expect("r"), 0);
        assert_eq!(b.contar("checagens").expect("c"), 0);
    }

    #[test]
    fn lojas_da_api_e_indisponiveis() {
        let mut b = Banco::em_memoria().expect("banco");
        b.salvar_lojas(&[loja("x", "Velha")]).expect("velha");
        let g = |id: &str, d| LojaGerenciar {
            loja: loja(id, &format!("Loja {id}")),
            disponivel: true,
            distancia: Some(d),
        };
        b.salvar_lojas_api(&[g("a", 1.5), g("b", 3.0)], &["a".into(), "b".into()])
            .expect("grava");
        let l = b.lojas_gerenciar().expect("lojas");
        let x = l.iter().find(|l| l.loja.market_id == "x").expect("x fica");
        assert!(!x.disponivel);
        let a = l.iter().find(|l| l.loja.market_id == "a").expect("a");
        assert_eq!((a.disponivel, a.distancia), (true, Some(1.5)));
        // loja de outro CEP, salva sem busca do CEP principal: fica "nao entrega"
        let mut fora = g("f", 0.0);
        fora.disponivel = false;
        fora.distancia = None;
        b.salvar_lojas_api(&[g("a", 1.5), fora], &[]).expect("fora");
        let l = b.lojas_gerenciar().expect("lojas");
        let f = l.iter().find(|l| l.loja.market_id == "f").expect("f");
        assert_eq!((f.disponivel, f.distancia), (false, None));
    }

    #[test]
    fn pendentes_e_ultimas_checagens() {
        let mut b = Banco::em_memoria().expect("banco");
        b.salvar_produtos(&[produto("1", "Coca")]).expect("p");
        let aviso = AvisoGravar {
            tipo: "preco".into(),
            anterior: None,
            novo: Some(90),
            texto: "x".into(),
        };
        b.gravar_checagem(&checagem(vec![ResultadoGravar {
            barcode: "1".into(),
            motivo: "novo".into(),
            avisos: vec![aviso.clone(), aviso],
            ..ResultadoGravar::default()
        }]))
        .expect("grava");
        assert!(b.ultimas_checagens().expect("u").contains_key("1"));
        let p = b.avisos_pendentes().expect("p");
        assert_eq!(p.len(), 2);
        assert!(p[0].id < p[1].id, "mais antigo primeiro");
        b.marcar_notificados(Some(&[p[0].id])).expect("n");
        assert_eq!(b.avisos_pendentes().expect("p").len(), 1);
        b.marcar_notificados(None).expect("todos");
        assert!(b.avisos_pendentes().expect("p").is_empty());
    }

    #[test]
    fn avisos_lidos() {
        let mut b = Banco::em_memoria().expect("banco");
        b.salvar_produtos(&[produto("1", "Coca")]).expect("p");
        let aviso = |t: &str| AvisoGravar {
            tipo: "preco".into(),
            anterior: Some(100),
            novo: Some(90),
            texto: t.into(),
        };
        b.gravar_checagem(&checagem(vec![ResultadoGravar {
            barcode: "1".into(),
            motivo: "mudou".into(),
            avisos: vec![aviso("um"), aviso("dois")],
            ..ResultadoGravar::default()
        }]))
        .expect("grava");
        let a = b.avisos(false, 10).expect("avisos");
        assert_eq!((a[0].texto.as_str(), a[0].nome.as_str()), ("dois", "Coca"));
        b.marcar_lido(Some(a[0].id)).expect("lido");
        assert_eq!(b.nao_lidos().expect("n"), 1);
        assert_eq!(b.avisos(true, 10).expect("n")[0].texto, "um");
        b.marcar_lido(None).expect("todos");
        assert_eq!(b.nao_lidos().expect("n"), 0);
    }

    #[test]
    fn resumo_por_produto() {
        let mut b = Banco::em_memoria().expect("banco");
        b.salvar_produtos(&[produto("1", "A"), produto("2", "B")])
            .expect("produtos");
        for (dia, menor) in [
            ("2026-12-15", 900),
            ("2026-12-16", 800),
            ("2026-12-16", 950),
        ] {
            let mut c = checagem(vec![ResultadoGravar {
                barcode: "1".into(),
                menor: Some(menor),
                motivo: "igual".into(),
                ..ResultadoGravar::default()
            }]);
            c.inicio = format!("{dia}T08:00:00-03:00");
            b.gravar_checagem(&c).expect("grava");
        }
        let r = b.resumo().expect("resumo");
        assert_eq!((r[0].dias, r[0].checagens), (2, 3));
        assert_eq!((r[0].menor, r[0].maior), (Some(800), Some(950)));
        assert_eq!((r[1].checagens, r[1].menor), (0, None));
    }

    #[test]
    fn precos_lojas_so_com_produto_ordenados_e_com_anterior() {
        let mut b = Banco::em_memoria().expect("banco");
        let preco = |m: &str, s, por: Option<i64>| PrecoGravar {
            market_id: m.into(),
            situacao: Some(s),
            por,
            ..PrecoGravar::default()
        };
        let res = |precos| ResultadoGravar {
            barcode: "789".into(),
            menor: Some(500),
            motivo: "novo".into(),
            precos,
            ..ResultadoGravar::default()
        };
        assert_eq!(b.precos_lojas("789", None).expect("vazio"), None);
        let c1 = b
            .gravar_checagem(&checagem(vec![res(vec![
                preco("a", Situacao::Ok, Some(600)),
                preco("b", Situacao::Ok, Some(500)),
            ])]))
            .expect("c1");
        let mut c = checagem(vec![res(vec![
            preco("a", Situacao::Ok, Some(550)),
            preco("b", Situacao::Ok, Some(500)),
            preco("c", Situacao::Ok, Some(520)),
            preco("d", Situacao::SemEstoque, Some(400)),
            preco("e", Situacao::SemProduto, None),
            preco("f", Situacao::SemResposta, None),
        ])]);
        c.inicio = "2026-12-16T09:00:00-03:00".into();
        let c2 = b.gravar_checagem(&c).expect("c2");
        let u = b.precos_lojas("789", None).expect("ultima").expect("tem");
        assert_eq!(u.checagem, c2);
        let ids: Vec<_> = u.linhas.iter().map(|l| l.market_id.as_str()).collect();
        assert_eq!(ids, ["b", "c", "a"]);
        assert_eq!(u.linhas[0].anterior, Some(500));
        assert_eq!(u.linhas[1].anterior, None);
        assert_eq!(u.linhas[2].anterior, Some(600));
        let p = b.precos_lojas("789", Some(c1)).expect("c1").expect("tem");
        assert_eq!(p.linhas.len(), 2);
        assert!(p.linhas.iter().all(|l| l.anterior.is_none()));
        assert_eq!(b.precos_lojas("789", Some(9999)).expect("nada"), None);
    }
}
