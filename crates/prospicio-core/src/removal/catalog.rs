//! Catalogo delle cancellazioni, da JustDeleteMe (MIT).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::domain::registrable;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Difficulty {
    Easy,
    Medium,
    Hard,
    Limited,
    Impossible,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    pub url: String,
    pub url_it: Option<String>,
    pub difficulty: Difficulty,
    pub notes: Option<String>,
    pub notes_it: Option<String>,
    pub email: Option<String>,
    pub domains: Vec<String>,
}

#[derive(Serialize, Deserialize)]
pub struct CatalogFile {
    pub commit: String,
    pub entries: Vec<Entry>,
}

pub struct Catalog {
    entries: Vec<Entry>,
    by_domain: HashMap<String, usize>,
}

static DATA: &[u8] = include_bytes!("../../../../data/justdeleteme.bin");

impl Catalog {
    pub fn load() -> Catalog {
        let file: CatalogFile = postcard::from_bytes(DATA).expect("catalogo incorporato valido");
        Self::new(file.entries)
    }

    pub fn new(entries: Vec<Entry>) -> Catalog {
        let mut by_domain = HashMap::new();
        for (i, e) in entries.iter().enumerate() {
            for d in &e.domains {
                by_domain.entry(d.clone()).or_insert(i);
            }
        }
        Catalog { entries, by_domain }
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Cerca l'host e poi i domini superiori: `it.esempio.com`, `esempio.com`.
    pub fn lookup(&self, host: &str) -> Option<&Entry> {
        let mut rest = host;
        loop {
            if let Some(i) = self.by_domain.get(rest) {
                return Some(&self.entries[*i]);
            }
            rest = rest.split_once('.')?.1;
            if !rest.contains('.') {
                return None;
            }
        }
    }

    /// Chiave unica del sito: il primo dominio della voce, oppure il dominio registrabile.
    pub fn site_key(&self, host: &str) -> String {
        self.lookup(host).map_or_else(|| registrable(host), |e| e.domains[0].clone())
    }

    pub fn display_name(&self, site_key: &str) -> String {
        self.lookup(site_key).map_or_else(|| site_key.to_string(), |e| e.name.clone())
    }
}
