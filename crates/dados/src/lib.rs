//! Banco SQLite: lojas, produtos, checagens, precos, campanhas, avisos e estado.
//! Sem rede nem tela.

mod banco;
mod esquema;
pub mod importar;

pub use banco::*;
