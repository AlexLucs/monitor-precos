//! Constantes da API e limites, copiados do mateusmais_to_rss_v8.py (VERSAO 8.2).

use std::time::Duration;

pub const API_BASE: &str = "https://app.mateusmais.com.br/api";
pub const CAMINHO_LOJAS: &str = "/products/market-category-group/";
/// Todas as lojas por estado e cidade (a tela "Selecione sua cidade" do site).
pub const CAMINHO_POR_ESTADO: &str = "/products/market/by_states/";
pub const CAMINHO_BUSCA: &str = "/products/internal/v1/service/priority";
pub const CAMINHO_LOTE: &str = "/products/internal/v1/service/priority/queries";
pub const INDICE_BUSCA: &str = "SHOWCASE_catalog_product_api_index_PROD_total_quantity_sold_desc";
pub const INDICE_LOTE: &str = "SHOWCASE_catalog_product_api_index_PROD";
pub const SERVICO: &str = "meilisearch";
pub const FACETS: [&str; 3] = ["specification.*", "brand", "nodes"];

pub const HITS_CODIGO: usize = 5;
pub const MAX_CODIGOS_GRUPO: usize = 20;
pub const PRAZO_REDE: Duration = Duration::from_secs(45);
pub const PRAZO_LOJAS: Duration = Duration::from_secs(8);
pub const TIMEOUT_CONEXAO: Duration = Duration::from_secs(4);
pub const TIMEOUT_OCIOSO: Duration = Duration::from_secs(10);
/// Limite do corpo ja descomprimido (o ureq descomprime o gzip sozinho e nao expoe o
/// tamanho comprimido); e ele que protege contra resposta gigante.
pub const MAX_DESCOMPRIMIDO: u64 = 20 * 1024 * 1024;
