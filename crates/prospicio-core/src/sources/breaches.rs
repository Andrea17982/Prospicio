//! Violazioni, da Have I Been Pwned (CC BY 4.0). Solo servizio, data e tipi di dato.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::net::{Net, NetError, Request, encode};

const API: &str = "https://haveibeenpwned.com/api/v3";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all(deserialize = "PascalCase"))]
pub struct Breach {
    pub name: String,
    pub title: String,
    #[serde(default)]
    pub domain: String,
    #[serde(rename(deserialize = "BreachDate"))]
    pub date: String,
    #[serde(default, rename(deserialize = "DataClasses"))]
    pub classes: Vec<String>,
    #[serde(default, rename(deserialize = "IsSensitive"))]
    pub sensitive: bool,
}

/// Forma salvata nell'archivio, con gli stessi nomi dei campi in scrittura e in lettura.
#[derive(Serialize, Deserialize)]
struct Saved(String, String, String, String, Vec<String>, bool);

impl Breach {
    pub fn to_saved(&self) -> String {
        let b = self.clone();
        serde_json::to_string(&Saved(b.name, b.title, b.domain, b.date, b.classes, b.sensitive))
            .expect("testo serializzabile")
    }

    pub fn from_saved(text: &str) -> Option<Breach> {
        let Saved(name, title, domain, date, classes, sensitive) = serde_json::from_str(text).ok()?;
        Some(Breach { name, title, domain, date, classes, sensitive })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HibpError {
    BadKey,
    Unavailable,
}

pub struct Hibp<'a> {
    pub net: &'a Net,
    pub key: &'a str,
    pub base: &'a str,
}

impl<'a> Hibp<'a> {
    pub fn new(net: &'a Net, key: &'a str) -> Self {
        Hibp { net, key, base: API }
    }

    pub async fn search(&self, email: &str) -> Result<Vec<Breach>, HibpError> {
        let url = format!("{}/breachedaccount/{}?truncateResponse=false", self.base, encode(email));
        for _ in 0..4 {
            let reply = self
                .net
                .send(Request {
                    url: &url,
                    headers: vec![("hibp-api-key", self.key.to_string())],
                    limit: Some(4 * 1024 * 1024),
                    ..Request::default()
                })
                .await
                .map_err(|_: NetError| HibpError::Unavailable)?;
            match reply.status {
                200 => return serde_json::from_slice(&reply.body).map_err(|_| HibpError::Unavailable),
                404 => return Ok(Vec::new()),
                401 | 403 => return Err(HibpError::BadKey),
                429 => {
                    let wait = reply
                        .headers
                        .get("retry-after")
                        .and_then(|v| v.to_str().ok()?.parse::<u64>().ok())
                        .unwrap_or(6);
                    tokio::time::sleep(Duration::from_secs(wait.min(60))).await;
                }
                _ => return Err(HibpError::Unavailable),
            }
        }
        Err(HibpError::Unavailable)
    }
}
