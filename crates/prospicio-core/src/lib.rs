//! Motore di Prospicio. Nessuna dipendenza grafica: tutto ciò che decide sta qui.

pub mod dates;
pub mod domain;
pub mod engine;
pub mod identity;
pub mod net;
pub mod ownership;
pub mod removal;
pub mod scan;
pub mod sources;
pub mod store;
pub mod vault;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
