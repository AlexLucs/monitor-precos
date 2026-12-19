//! Banco SQLite: lojas, produtos, checagens, precos, campanhas, avisos e estado.
//! Sem rede nem tela.

mod banco;
mod esquema;
mod estatisticas;
pub mod importar;

pub use banco::*;
pub use estatisticas::{Estatisticas, Mudanca};
