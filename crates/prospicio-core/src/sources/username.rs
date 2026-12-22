//! Username pubblici, dalle liste di WhatsMyName (CC BY-SA 4.0).

use serde::{Deserialize, Serialize};

use crate::domain::host_of;
use crate::net::{Net, Request, encode, json_escape};
use crate::scan::{HostGate, Outcome, Reason, Signal, check};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Site {
    pub name: String,
    pub check_url: String,
    pub page_url: String,
    pub post: Option<String>,
    pub headers: Vec<(String, String)>,
    pub found_code: u16,
    pub found_text: String,
    pub absent_code: u16,
    pub absent_text: String,
    pub strip: String,
    pub host: String,
    /// Dichiara una protezione: non viene interrogato, si apre a mano.
    pub protected: bool,
    pub sensitive: bool,
}

#[derive(Serialize, Deserialize)]
pub struct SitesFile {
    pub commit: String,
    pub sites: Vec<Site>,
}

static DATA: &[u8] = include_bytes!("../../../../data/whatsmyname.bin");

pub fn load() -> Vec<Site> {
    let file: SitesFile = postcard::from_bytes(DATA).expect("lista incorporata valida");
    file.sites
}

/// Nome casuale di 16 caratteri: nessuno dovrebbe averlo registrato.
pub fn random_name() -> String {
    const CHARS: &[u8] = b"bcdfghjklmnpqrstvwxz0123456789";
    let mut raw = [0u8; 16];
    getrandom::fill(&mut raw).expect("generatore casuale di sistema");
    let mut name: String = raw.iter().map(|b| CHARS[*b as usize % CHARS.len()] as char).collect();
    name.replace_range(0..1, "q");
    name
}

impl Site {
    fn account(&self, username: &str) -> String {
        username.chars().filter(|c| !self.strip.contains(*c)).collect()
    }

    pub fn page(&self, username: &str) -> String {
        self.page_url.replace("{account}", &encode(&self.account(username)))
    }

    async fn once(&self, net: &Net, gate: &HostGate, username: &str) -> Outcome {
        let account = self.account(username);
        if account.is_empty() {
            return Outcome::NotFound;
        }
        let url = self.check_url.replace("{account}", &encode(&account));
        let json = self.post.as_deref().is_some_and(|b| b.trim_start().starts_with(['{', '[']));
        let value = if json { json_escape(&account) } else { encode(&account) };
        let request = Request {
            url: &url,
            post: self.post.as_ref().map(|b| b.replace("{account}", &value)),
            headers: self.headers.iter().map(|(k, v)| (k.as_str(), v.clone())).collect(),
            ..Request::default()
        };
        let present = Signal { status: self.found_code, text: &self.found_text };
        let absent = Signal { status: self.absent_code, text: &self.absent_text };
        let host = host_of(&url).unwrap_or_else(|| self.host.clone());
        gate.run(&host, check(net, request, &present, &absent)).await
    }

    /// Controlla uno username. Un "trovato" vale solo se un nome inventato non risulta trovato.
    pub async fn check(
        &self,
        net: &Net,
        gate: &HostGate,
        username: &str,
        reliable: &mut Option<bool>,
    ) -> Outcome {
        if self.protected {
            return Outcome::Unverifiable(Reason::Blocked);
        }
        let outcome = self.once(net, gate, username).await;
        if outcome != Outcome::Found {
            return outcome;
        }
        if reliable.is_none() {
            *reliable = Some(self.once(net, gate, &random_name()).await != Outcome::Found);
        }
        if *reliable == Some(true) { Outcome::Found } else { Outcome::Unverifiable(Reason::Unreliable) }
    }
}
