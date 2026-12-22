//! Client HTTP unico: HTTPS obbligatorio, nessun reindirizzamento automatico, risposte limitate.

use std::time::Duration;

use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use reqwest::{Client, Method, redirect};
use url::Url;

pub const MAX_BODY: usize = 512 * 1024;
/// L'indirizzo privacy sta spesso in fondo: qui serve la pagina intera.
const MAX_PAGE: usize = 3 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Clone)]
pub struct Net {
    client: Client,
    loopback_only: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetError {
    /// Indirizzo non ammesso: non `https`, oppure fuori da 127.0.0.1 nei test.
    Forbidden,
    Timeout,
    Network,
}

#[derive(Default)]
pub struct Request<'a> {
    pub url: &'a str,
    pub post: Option<String>,
    pub headers: Vec<(&'a str, String)>,
    pub limit: Option<usize>,
    pub no_retry: bool,
}

pub struct Reply {
    pub status: u16,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
    pub truncated: bool,
}

impl Net {
    pub fn new() -> Result<Net, String> {
        Self::build(false)
    }

    /// Per i test: qualunque host diverso da 127.0.0.1 viene rifiutato.
    pub fn loopback() -> Result<Net, String> {
        Self::build(true)
    }

    fn build(loopback_only: bool) -> Result<Net, String> {
        let agent = format!("Prospicio/{} (+{})", crate::VERSION, crate::REPOSITORY);
        let mut builder = Client::builder()
            .user_agent(agent)
            .redirect(redirect::Policy::none())
            .timeout(TIMEOUT)
            .https_only(!loopback_only);
        if loopback_only {
            builder = builder.no_proxy();
        }
        let client = builder.build().map_err(|e| e.to_string())?;
        Ok(Net { client, loopback_only })
    }

    fn allowed(&self, url: &Url) -> bool {
        if self.loopback_only { url.host_str() == Some("127.0.0.1") } else { url.scheme() == "https" }
    }

    pub async fn send(&self, req: Request<'_>) -> Result<Reply, NetError> {
        let url = Url::parse(req.url).map_err(|_| NetError::Forbidden)?;
        if !self.allowed(&url) {
            return Err(NetError::Forbidden);
        }
        let first = self.once(&url, &req).await;
        // Un solo nuovo tentativo, e solo per errori di rete.
        if matches!(first, Err(NetError::Network)) && !req.no_retry {
            tokio::time::sleep(Duration::from_millis(400)).await;
            return self.once(&url, &req).await;
        }
        first
    }

    /// Legge una pagina pubblica seguendo i reindirizzamenti, solo verso indirizzi ammessi.
    pub async fn page(&self, address: &str) -> Result<(Url, Reply), NetError> {
        let mut url = Url::parse(address).map_err(|_| NetError::Forbidden)?;
        for _ in 0..6 {
            if !self.loopback_only {
                if url.scheme() == "http" {
                    let _ = url.set_scheme("https");
                }
                if crate::domain::safe_https(url.as_str()).is_none() {
                    return Err(NetError::Forbidden);
                }
            }
            let headers =
                vec![("accept", "text/html,*/*;q=0.8".into()), ("accept-language", "it,en;q=0.8".into())];
            let request = Request { url: url.as_str(), headers, limit: Some(MAX_PAGE), ..Request::default() };
            let reply = self.send(request).await?;
            let next = reply.headers.get("location").and_then(|v| v.to_str().ok());
            match next.filter(|_| (300..400).contains(&reply.status)).and_then(|n| url.join(n).ok()) {
                Some(to) => url = to,
                None => return Ok((url, reply)),
            }
        }
        Err(NetError::Network)
    }

    async fn once(&self, url: &Url, req: &Request<'_>) -> Result<Reply, NetError> {
        let method = if req.post.is_some() { Method::POST } else { Method::GET };
        let mut headers = HeaderMap::new();
        for (name, value) in &req.headers {
            // Lo User-Agent resta quello dichiarato da Prospicio.
            if name.eq_ignore_ascii_case("user-agent") {
                continue;
            }
            if let (Ok(n), Ok(v)) = (name.parse::<HeaderName>(), HeaderValue::from_str(value)) {
                headers.insert(n, v);
            }
        }
        let mut builder = self.client.request(method, url.clone()).headers(headers);
        if let Some(body) = &req.post {
            builder = builder.body(body.clone());
        }
        let fail = |e: reqwest::Error| {
            if e.is_timeout() { NetError::Timeout } else { NetError::Network }
        };
        let mut res = builder.send().await.map_err(fail)?;
        let limit = req.limit.unwrap_or(MAX_BODY);
        let (mut body, mut truncated) = (Vec::new(), false);
        while let Some(chunk) = res.chunk().await.map_err(fail)? {
            let room = limit - body.len();
            if chunk.len() > room {
                body.extend_from_slice(&chunk[..room]);
                truncated = true;
                break;
            }
            body.extend_from_slice(&chunk);
        }
        Ok(Reply { status: res.status().as_u16(), headers: res.headers().clone(), body, truncated })
    }
}

/// Codifica percentuale di un valore da inserire in un indirizzo.
pub fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Valore da inserire dentro una stringa JSON, senza virgolette esterne.
pub fn json_escape(value: &str) -> String {
    let quoted = serde_json::Value::from(value).to_string();
    quoted[1..quoted.len() - 1].to_string()
}
