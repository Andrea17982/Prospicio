//! Fonti di ricerca. Ognuna può fallire senza bloccare le altre.

use serde::{Deserialize, Serialize};

pub mod breaches;
pub mod dossier;
pub mod email;
pub mod mailbox;
pub mod passwords;
pub mod username;
pub mod web;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Source {
    Passwords,
    Username,
    Breach,
    Email,
    Mailbox,
    Manual,
}

impl Source {
    pub const ALL: [Source; 6] =
        [Source::Passwords, Source::Username, Source::Breach, Source::Email, Source::Mailbox, Source::Manual];

    pub fn key(self) -> &'static str {
        match self {
            Source::Passwords => "passwords",
            Source::Username => "username",
            Source::Breach => "breach",
            Source::Email => "email",
            Source::Mailbox => "mailbox",
            Source::Manual => "manual",
        }
    }

    pub fn from_key(key: &str) -> Option<Source> {
        Source::ALL.into_iter().find(|s| s.key() == key)
    }
}

/// Fonti accese. Email registrata parte spenta: i siti ricevono l'indirizzo cercato.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Enabled {
    pub username: bool,
    pub email: bool,
    pub breaches: bool,
    pub mailbox: bool,
    /// Siti per adulti, di incontri, di salute e di politica.
    pub sensitive: bool,
}

impl Default for Enabled {
    fn default() -> Self {
        Enabled { username: true, email: false, breaches: true, mailbox: true, sensitive: false }
    }
}
