//! Casella di posta in sola lettura (`EXAMINE`): solo intestazioni, mai il corpo dei messaggi.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use mail_parser::MessageParser;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_rustls::rustls::pki_types::ServerName;
use tokio_rustls::rustls::{ClientConfig, RootCertStore, crypto::aws_lc_rs};
use tokio_rustls::{TlsConnector, client::TlsStream};

const STEP: Duration = Duration::from_secs(45);
const MAX_LITERAL: usize = 1024 * 1024;
const MAX_LINE: u64 = 1024 * 1024;
const MAX_MESSAGES: u32 = 20_000;
const BATCH: u32 = 400;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hosts {
    pub imap: String,
    pub smtp: String,
    /// 465 (TLS diretto) oppure 587 (STARTTLS).
    pub smtp_port: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Provider {
    Known {
        hosts: Hosts,
        help: Option<&'static str>,
    },
    /// Microsoft non accetta più password nei programmi di posta.
    Unsupported,
    Unknown,
}

pub fn provider(email: &str) -> Provider {
    let domain = email.rsplit('@').next().unwrap_or_default();
    let known = |imap: &str, smtp: &str, smtp_port, help| Provider::Known {
        hosts: Hosts { imap: imap.into(), smtp: smtp.into(), smtp_port },
        help,
    };
    match domain {
        "gmail.com" | "googlemail.com" => {
            known("imap.gmail.com", "smtp.gmail.com", 465, Some("https://myaccount.google.com/apppasswords"))
        }
        "icloud.com" | "me.com" | "mac.com" => known(
            "imap.mail.me.com",
            "smtp.mail.me.com",
            587,
            Some("https://account.apple.com/account/manage"),
        ),
        "yahoo.com" | "yahoo.it" | "ymail.com" => known(
            "imap.mail.yahoo.com",
            "smtp.mail.yahoo.com",
            465,
            Some("https://login.yahoo.com/account/security"),
        ),
        "libero.it" | "inwind.it" | "iol.it" | "blu.it" => {
            known("imapmail.libero.it", "smtp.libero.it", 465, None)
        }
        "virgilio.it" | "tin.it" | "alice.it" | "tim.it" => {
            known("in.virgilio.it", "out.virgilio.it", 465, None)
        }
        "tiscali.it" => known("imap.tiscali.it", "smtp.tiscali.it", 465, None),
        "fastmail.com" => known(
            "imap.fastmail.com",
            "smtp.fastmail.com",
            465,
            Some("https://app.fastmail.com/settings/security/apps"),
        ),
        "gmx.com" | "gmx.net" => known("imap.gmx.com", "mail.gmx.com", 465, None),
        d if ["outlook.", "hotmail.", "live.", "msn."].iter().any(|p| d.starts_with(p)) => {
            Provider::Unsupported
        }
        _ => Provider::Unknown,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MailError {
    Login,
    Network,
    Protocol,
}

impl From<std::io::Error> for MailError {
    fn from(_: std::io::Error) -> Self {
        MailError::Network
    }
}

pub struct Imap<S> {
    io: BufReader<S>,
    tag: u32,
}

/// Una risposta del server: il testo della riga e i blocchi letterali che contiene.
struct Response {
    line: String,
    literals: Vec<Vec<u8>>,
}

pub async fn connect(host: &str) -> Result<Imap<TlsStream<TcpStream>>, MailError> {
    let roots = RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    let config = ClientConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(|_| MailError::Protocol)?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let name = ServerName::try_from(host.to_string()).map_err(|_| MailError::Network)?;
    let work = async {
        let tcp = TcpStream::connect((host, 993)).await?;
        TlsConnector::from(Arc::new(config)).connect(name, tcp).await
    };
    let stream = timeout(STEP, work).await.map_err(|_| MailError::Network)??;
    Imap::start(stream).await
}

fn quoted(value: &str) -> Result<String, MailError> {
    if !value.is_ascii() || value.chars().any(char::is_control) {
        return Err(MailError::Login);
    }
    Ok(format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\"")))
}

impl<S: AsyncRead + AsyncWrite + Unpin> Imap<S> {
    pub async fn start(stream: S) -> Result<Self, MailError> {
        let mut imap = Imap { io: BufReader::new(stream), tag: 0 };
        let hello = timeout(STEP, imap.response()).await.map_err(|_| MailError::Network)??;
        if hello.line.starts_with("* OK") { Ok(imap) } else { Err(MailError::Protocol) }
    }

    async fn line(&mut self) -> Result<String, MailError> {
        let mut raw = Vec::new();
        (&mut self.io).take(MAX_LINE).read_until(b'\n', &mut raw).await?;
        if raw.last() != Some(&b'\n') {
            return Err(MailError::Network);
        }
        Ok(String::from_utf8_lossy(&raw).trim_end().to_string())
    }

    async fn response(&mut self) -> Result<Response, MailError> {
        let mut out = Response { line: String::new(), literals: Vec::new() };
        loop {
            let part = self.line().await?;
            out.line.push_str(&part);
            let size = part.strip_suffix('}').and_then(|p| p.rsplit_once('{')?.1.parse::<usize>().ok());
            let Some(size) = size else { return Ok(out) };
            if size > MAX_LITERAL || out.literals.len() > 16 {
                return Err(MailError::Protocol);
            }
            let mut literal = vec![0; size];
            self.io.read_exact(&mut literal).await?;
            out.literals.push(literal);
        }
    }

    /// Invia un comando e restituisce le risposte non etichettate, oppure `None` se il server rifiuta.
    async fn command(&mut self, text: &str) -> Result<Option<Vec<Response>>, MailError> {
        self.tag += 1;
        let tag = format!("P{} ", self.tag);
        let work = async {
            self.io.write_all(format!("{tag}{text}\r\n").as_bytes()).await?;
            self.io.flush().await?;
            let mut out = Vec::new();
            loop {
                let r = self.response().await?;
                if let Some(status) = r.line.strip_prefix(&tag) {
                    return Ok(status.starts_with("OK").then_some(out));
                }
                out.push(r);
            }
        };
        timeout(STEP, work).await.map_err(|_| MailError::Network)?
    }

    pub async fn login(&mut self, user: &str, password: &str) -> Result<(), MailError> {
        let text = format!("LOGIN {} {}", quoted(user)?, quoted(password)?);
        self.command(&text).await?.map(|_| ()).ok_or(MailError::Login)
    }

    pub async fn logout(&mut self) {
        let _ = self.command("LOGOUT").await;
    }

    /// "Tutti i messaggi" se il servizio la espone (Gmail), altrimenti la posta in arrivo.
    async fn best_folder(&mut self) -> Result<String, MailError> {
        let folders = self.command("LIST \"\" \"*\"").await?.unwrap_or_default();
        let all = folders.iter().find(|r| r.line.contains("\\All")).and_then(|r| {
            let name = r.line.trim_end().strip_suffix('"')?.rsplit_once(" \"")?.1;
            Some(format!("\"{name}\""))
        });
        Ok(all.unwrap_or_else(|| "INBOX".into()))
    }

    /// Legge le intestazioni dei messaggi più recenti. `progress` riceve la frazione completata.
    pub async fn headers(
        &mut self,
        mut each: impl FnMut(&[u8]),
        mut progress: impl FnMut(f32),
    ) -> Result<(), MailError> {
        let folder = self.best_folder().await?;
        let mut opened = self.command(&format!("EXAMINE {folder}")).await?;
        if opened.is_none() {
            opened = self.command("EXAMINE INBOX").await?;
        }
        let total = opened
            .ok_or(MailError::Protocol)?
            .iter()
            .find_map(|r| r.line.strip_prefix("* ")?.strip_suffix(" EXISTS")?.parse::<u32>().ok())
            .unwrap_or(0);
        let first = total.saturating_sub(MAX_MESSAGES) + 1;
        let mut from = first;
        while from <= total {
            let to = (from + BATCH - 1).min(total);
            let fetch = format!(
                "FETCH {from}:{to} (BODY.PEEK[HEADER.FIELDS (FROM DATE SUBJECT LIST-UNSUBSCRIBE \
                LIST-UNSUBSCRIBE-POST AUTHENTICATION-RESULTS)])"
            );
            for r in self.command(&fetch).await?.ok_or(MailError::Protocol)? {
                r.literals.iter().for_each(|l| each(l));
            }
            progress((to - first + 1) as f32 / (total - first + 1) as f32);
            from = to + 1;
        }
        Ok(())
    }
}

/// Come ci si può disiscrivere da una lista.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unsubscribe {
    /// Indirizzo per la disiscrizione con un clic (RFC 8058), solo se la firma DKIM è valida.
    pub one_click: Option<String>,
    pub mailto: Option<String>,
    pub page: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sender {
    pub host: String,
    pub name: String,
    pub messages: u32,
    pub last_seen: i64,
    pub signup: bool,
    pub receipt: bool,
    pub unsubscribe: Option<Unsubscribe>,
}

#[derive(Default)]
pub struct Collector(HashMap<String, Sender>);

/// Domini di posta personale: chi scrive da qui è una persona, non un servizio.
const PERSONAL: &[&str] = &[
    "gmail.com",
    "googlemail.com",
    "outlook.com",
    "outlook.it",
    "hotmail.com",
    "hotmail.it",
    "live.com",
    "live.it",
    "msn.com",
    "yahoo.com",
    "yahoo.it",
    "ymail.com",
    "icloud.com",
    "me.com",
    "mac.com",
    "libero.it",
    "virgilio.it",
    "alice.it",
    "tin.it",
    "tim.it",
    "tiscali.it",
    "inwind.it",
    "iol.it",
    "fastmail.com",
    "proton.me",
    "protonmail.com",
    "gmx.com",
    "gmx.net",
    "pec.it",
    "legalmail.it",
];

const SIGNUP: &[&str] = &[
    "benvenut",
    "welcome",
    "conferma la tua email",
    "conferma il tuo indirizzo",
    "conferma registrazione",
    "registrazione",
    "verifica il tuo",
    "verifica la tua email",
    "attiva il tuo account",
    "account creato",
    "verify your",
    "confirm your email",
    "confirm your account",
    "activate your account",
    "account created",
];
const RECEIPT: &[&str] = &[
    "rinnovo",
    "il tuo abbonamento",
    "your subscription",
    "ricevuta di pagamento",
    "ricevuta del pagamento",
    "payment receipt",
    "your receipt from",
    "renewal",
];

/// Valori di un'intestazione, con le righe continuate riunite.
fn raw_values(block: &str, name: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut inside = false;
    for line in block.lines() {
        if line.starts_with([' ', '\t']) {
            if let (true, Some(last)) = (inside, out.last_mut()) {
                last.push(' ');
                last.push_str(line.trim());
            }
            continue;
        }
        inside = false;
        if let Some((n, v)) = line.split_once(':')
            && n.trim().eq_ignore_ascii_case(name)
        {
            out.push(v.trim().to_string());
            inside = true;
        }
    }
    out
}

pub fn unsubscribe_links(block: &str) -> Option<Unsubscribe> {
    let list = raw_values(block, "List-Unsubscribe").into_iter().next()?;
    let post = raw_values(block, "List-Unsubscribe-Post")
        .first()
        .is_some_and(|v| v.replace(' ', "").eq_ignore_ascii_case("List-Unsubscribe=One-Click"));
    // Vale solo la prima intestazione: l'ha aggiunta il server che ha ricevuto il messaggio.
    let signed = raw_values(block, "Authentication-Results")
        .first()
        .is_some_and(|v| v.to_ascii_lowercase().contains("dkim=pass"));
    let mut out = Unsubscribe::default();
    for part in list.split('<').skip(1).filter_map(|p| p.split_once('>')) {
        let link: String = part.0.split_whitespace().collect();
        if link.len() > 4096 {
            continue;
        }
        if link.to_ascii_lowercase().starts_with("mailto:") {
            out.mailto.get_or_insert(link);
        } else if crate::domain::safe_https(&link).is_some() {
            out.page.get_or_insert(link);
        }
    }
    if post && signed {
        out.one_click = out.page.clone();
    }
    (out != Unsubscribe::default()).then_some(out)
}

impl Collector {
    pub fn add(&mut self, block: &[u8]) {
        let Some(mail) = MessageParser::default().parse(block) else {
            return;
        };
        let Some(from) = mail.from().and_then(|a| a.first()) else {
            return;
        };
        let address = from.address().unwrap_or_default().to_lowercase();
        let Some(host) = address.rsplit_once('@').and_then(|(_, d)| crate::domain::host_of(d)) else {
            return;
        };
        if PERSONAL.contains(&host.as_str()) {
            return;
        }
        let subject = mail.subject().unwrap_or_default().to_lowercase();
        let unsubscribe = unsubscribe_links(&String::from_utf8_lossy(block));
        let signup = SIGNUP.iter().any(|k| subject.contains(k));
        let receipt = RECEIPT.iter().any(|k| subject.contains(k));
        if !signup && !receipt && unsubscribe.is_none() {
            return;
        }
        let at = mail.date().map_or(0, |d| d.to_timestamp());
        let name: String =
            from.name().unwrap_or(&host).chars().filter(|c| !c.is_control()).take(60).collect();
        let s = self.0.entry(host.clone()).or_insert_with(|| Sender {
            host,
            name: name.clone(),
            messages: 0,
            last_seen: 0,
            signup: false,
            receipt: false,
            unsubscribe: None,
        });
        s.messages += 1;
        s.signup |= signup;
        s.receipt |= receipt;
        if at >= s.last_seen {
            s.last_seen = at;
            s.name = name;
        }
        // I messaggi arrivano dal più vecchio: restano i collegamenti più recenti.
        if unsubscribe.is_some() {
            s.unsubscribe = unsubscribe;
        }
    }

    pub fn finish(self) -> Vec<Sender> {
        let mut out: Vec<Sender> = self.0.into_values().collect();
        out.sort_by(|a, b| b.messages.cmp(&a.messages).then_with(|| a.host.cmp(&b.host)));
        out
    }
}
