//! Email già registrata: solo controlli dichiarativi, revisionati e senza effetti collaterali.

use serde::Deserialize;

use crate::net::{Net, Request, encode, json_escape};
use crate::scan::{HostGate, Outcome, Signal, check};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Expected {
    status: u16,
    contains: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmailSite {
    pub name: String,
    pub domain: String,
    url: String,
    /// Corpo di una richiesta POST. Se manca, la richiesta è GET.
    body: Option<String>,
    content_type: Option<String>,
    taken: Expected,
    free: Expected,
    pub reviewed: String,
    side_effects: String,
}

macro_rules! sites {
    ($($file:literal),* $(,)?) => {
        &[$(($file, include_str!(concat!("../../../../data/email/", $file, ".toml")))),*]
    };
}

const FILES: &[(&str, &str)] = sites![
    "anydo",
    "bandlab",
    "chess",
    "firefox",
    "freelancer",
    "gravatar",
    "lastpass",
    "openpgp",
    "plurk",
    "spotify",
    "ubuntu",
    "x",
];

/// Rifiuta le voci senza revisione o con possibili effetti collaterali.
pub fn parse(text: &str) -> Result<EmailSite, String> {
    let site: EmailSite = toml::from_str(text).map_err(|e| e.to_string())?;
    let date_ok = site.reviewed.len() == 10 && site.reviewed.split('-').count() == 3;
    if site.side_effects != "none" || !date_ok {
        return Err(format!("{}: voce non revisionata", site.name));
    }
    if !site.url.starts_with("https://") || site.taken.contains.is_empty() {
        return Err(format!("{}: voce incompleta", site.name));
    }
    Ok(site)
}

pub fn load() -> Vec<EmailSite> {
    FILES.iter().map(|(name, text)| parse(text).unwrap_or_else(|e| panic!("{name}: {e}"))).collect()
}

fn sha256_hex(value: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(value.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

impl EmailSite {
    pub async fn check(&self, net: &Net, gate: &HostGate, email: &str) -> Outcome {
        let hash = sha256_hex(email);
        let url = self.url.replace("{email}", &encode(email)).replace("{sha256}", &hash);
        let kind = self.content_type.as_deref().unwrap_or("application/json");
        let value = if kind.contains("json") { json_escape(email) } else { encode(email) };
        let request = Request {
            url: &url,
            post: self.body.as_ref().map(|b| b.replace("{email}", &value)),
            headers: if self.body.is_some() { vec![("content-type", kind.to_string())] } else { vec![] },
            ..Request::default()
        };
        let present = Signal { status: self.taken.status, text: &self.taken.contains };
        let absent = Signal { status: self.free.status, text: &self.free.contains };
        gate.run(&self.domain, check(net, request, &present, &absent)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_entries_are_reviewed() {
        assert_eq!(load().len(), FILES.len());
    }

    #[test]
    fn unreviewed_entries_are_rejected() {
        let text = include_str!("../../../../data/email/firefox.toml");
        assert!(parse(&text.replace("side_effects = \"none\"", "side_effects = \"email\"")).is_err());
        assert!(parse(&text.replace("reviewed = \"2026-12-22\"", "reviewed = \"\"")).is_err());
    }
}
