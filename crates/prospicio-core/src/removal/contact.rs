//! Cosa può fare Prospicio da solo per un sito: trovare a chi scrivere e capire se la pagina
//! funziona. Legge solo pagine pubbliche del sito, senza inviare dati della persona.

use std::collections::VecDeque;

use url::Url;

use crate::domain::registrable;
use crate::identity::{Kind, normalize};
use crate::net::{Net, NetError};

/// Pagine lette al massimo per trovare un indirizzo.
const MAX_PAGES: usize = 6;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contact {
    pub email: String,
    /// Indirizzo privacy del catalogo o dello stesso sito. Altrimenti la persona lo deve controllare.
    pub sure: bool,
    /// Pagina in cui è pubblicato. `None` se viene dal catalogo o da una richiesta precedente.
    pub page: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    Works,
    /// Il sito filtra i programmi: nel browser può funzionare.
    Unknown,
    /// Errore del sito, con il codice HTTP o di Cloudflare.
    Broken(u16),
    Missing,
    Unreachable,
}

impl Health {
    pub fn down(self) -> bool {
        matches!(self, Health::Broken(_) | Health::Missing | Health::Unreachable)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub contact: Option<Contact>,
    pub health: Health,
    /// Informativa privacy trovata sul sito.
    pub policy: Option<String>,
    /// Il dominio spedisce email per conto di altri: lì non c'è un account da cancellare.
    pub relay: bool,
}

/// Domini usati dai servizi di invio per spedire le newsletter dei loro clienti.
const RELAYS: &[&str] = &[
    "vresp.com",
    "mailchimpapp.net",
    "mcsv.net",
    "mcdlv.net",
    "rsgsv.net",
    "list-manage.com",
    "sendgrid.net",
    "mailgun.org",
    "mailgun.net",
    "amazonses.com",
    "sparkpostmail.com",
    "brevosend.com",
    "ccsend.com",
    "cmail19.com",
    "cmail20.com",
    "createsend.com",
    "exacttarget.com",
    "mlsend.com",
    "hubspotemail.net",
    "klaviyomail.com",
    "mktomail.com",
];

pub fn is_relay(host: &str) -> bool {
    RELAYS.contains(&registrable(host).as_str())
}

pub fn classify(result: &Result<(u16, String), NetError>) -> Health {
    let (status, body) = match result {
        Ok((s, b)) => (*s, b),
        Err(NetError::Forbidden) => return Health::Unknown,
        Err(_) => return Health::Unreachable,
    };
    if status >= 400
        && let Some(code) = cloudflare_code(body)
    {
        // Questi codici sono blocchi verso chi visita, non guasti del sito.
        let blocked = matches!(code, 1005..=1013 | 1015 | 1020);
        return if blocked { Health::Unknown } else { Health::Broken(code) };
    }
    match status {
        404 | 410 => Health::Missing,
        503 if body.contains("challenge") => Health::Unknown,
        500.. => Health::Broken(status),
        200..400 => Health::Works,
        _ => Health::Unknown,
    }
}

fn cloudflare_code(body: &str) -> Option<u16> {
    let low = body.to_ascii_lowercase();
    ["error code: 1", "error 1"].iter().find_map(|mark| {
        let at = low.find(mark)? + mark.len() - 1;
        let digits: String = low[at..].chars().take_while(char::is_ascii_digit).collect();
        digits.parse().ok().filter(|n| (1000..1200).contains(n))
    })
}

pub async fn plan(net: &Net, site_key: &str, home: &str, page: &str, known: Option<Contact>) -> Plan {
    if is_relay(site_key) {
        return Plan { contact: None, health: Health::Unknown, policy: None, relay: true };
    }
    let health = async {
        let reply = net.page(page).await.map(|(_, r)| (r.status, text(&r.body)));
        classify(&reply)
    };
    let search = async { if known.is_some() { (known, None) } else { find(net, site_key, home).await } };
    let (health, (contact, policy)) = tokio::join!(health, search);
    Plan { contact, health, policy, relay: false }
}

async fn find(net: &Net, site_key: &str, home: &str) -> (Option<Contact>, Option<String>) {
    let Ok(base) = Url::parse(home) else { return (None, None) };
    let mut queue: VecDeque<Url> = [base.clone()].into();
    let guesses = ["/privacy", "/privacy-policy"].iter().filter_map(|p| base.join(p).ok());
    let mut guesses: VecDeque<Url> = guesses.collect();
    let (mut seen, mut best, mut policy) = (Vec::<String>::new(), None::<(u8, Contact)>, None);
    while seen.len() < MAX_PAGES {
        let Some(url) = queue.pop_front().or_else(|| guesses.pop_front()) else { break };
        if seen.iter().any(|s| s == url.as_str()) {
            continue;
        }
        seen.push(url.to_string());
        let Ok((address, reply)) = net.page(url.as_str()).await else { continue };
        if !(200..300).contains(&reply.status) {
            continue;
        }
        let html = text(&reply.body);
        let is_home = seen.len() == 1;
        if !is_home && policy.is_none() {
            policy = Some(address.to_string());
        }
        for email in emails(&html) {
            let Some(score) = score(&email, site_key) else { continue };
            if best.as_ref().is_none_or(|(s, _)| score > *s) {
                let contact = Contact { email, sure: score == 3, page: Some(address.to_string()) };
                best = Some((score, contact));
            }
        }
        if best.as_ref().is_some_and(|(s, _)| *s == 3) {
            break;
        }
        // Le informative trovate passano davanti agli indirizzi tentati alla cieca.
        queue.extend(policy_links(&html, &address).into_iter().take(3));
    }
    (best.map(|(_, c)| c), policy)
}

fn text(body: &[u8]) -> String {
    String::from_utf8_lossy(body).into_owned()
}

/// Collegamenti all'informativa, i più probabili per primi.
fn policy_links(html: &str, base: &Url) -> Vec<Url> {
    let low = html.to_ascii_lowercase();
    let mut out: Vec<(u8, Url)> = Vec::new();
    for (at, _) in low.match_indices("<a ") {
        let Some(tag_len) = low[at..].find('>') else { break };
        let end = low[at + tag_len..].find("</a").map_or(at + tag_len, |n| at + tag_len + n);
        let Some(href) = attribute(&html[at..at + tag_len], "href") else { continue };
        let (target, label) = (href.to_ascii_lowercase(), &low[at + tag_len..end]);
        let about = |s: &str| {
            ["privacy", "datenschutz", "gdpr", "dati-personali", "dati personali", "data-protection"]
                .iter()
                .any(|w| s.contains(w))
        };
        if !about(&target) && !about(label) {
            continue;
        }
        let Ok(mut url) = base.join(&decode(&href)) else { continue };
        url.set_fragment(None);
        let rank = u8::from(target.contains("policy") || target.contains("informativa"))
            + u8::from(!target.contains("cookie")) * 2;
        if matches!(url.scheme(), "http" | "https") && !out.iter().any(|(_, u)| *u == url) {
            out.push((rank, url));
        }
    }
    out.sort_by_key(|(rank, _)| std::cmp::Reverse(*rank));
    out.into_iter().map(|(_, u)| u).collect()
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let at = tag.to_ascii_lowercase().find(&format!("{name}="))? + name.len() + 1;
    let rest = &tag[at..];
    let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''));
    let value = match quote {
        Some(q) => rest[1..].split(q).next()?,
        None => rest.split_whitespace().next()?,
    };
    Some(value.to_string())
}

fn decode(text: &str) -> String {
    let mut out = text.replace("&amp;", "&");
    for (from, to) in [
        ("&#64;", "@"),
        ("&#x40;", "@"),
        ("&commat;", "@"),
        ("%40", "@"),
        ("&#46;", "."),
        ("&period;", "."),
        ("[at]", "@"),
        ("(at)", "@"),
        ("[dot]", "."),
        (" @ ", "@"),
    ] {
        out = out.replace(from, to);
    }
    out
}

/// Indirizzi email presenti nella pagina, anche con le protezioni più comuni contro lo spam.
fn emails(html: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |raw: &str| {
        if let Some(email) = normalize(Kind::Email, raw)
            && !out.contains(&email)
        {
            out.push(email);
        }
    };
    for (at, mark) in html.match_indices("data-cfemail=") {
        let code = html[at + mark.len()..].trim_start_matches(['"', '\'']);
        let code: String = code.chars().take_while(char::is_ascii_hexdigit).collect();
        if let Some(email) = unprotect(&code) {
            add(&email);
        }
    }
    let plain = decode(html);
    let bytes = plain.as_bytes();
    let part = |b: u8| b.is_ascii_alphanumeric() || b"._-+".contains(&b);
    for (at, _) in plain.match_indices('@') {
        let start = bytes[..at].iter().rposition(|b| !part(*b)).map_or(0, |n| n + 1);
        let end = bytes[at + 1..].iter().position(|b| !part(*b)).map_or(bytes.len(), |n| at + 1 + n);
        add(plain[start..end].trim_matches(['.', '-']));
    }
    out
}

/// Cloudflare nasconde gli indirizzi con uno XOR: il primo byte è la chiave.
fn unprotect(code: &str) -> Option<String> {
    let bytes: Vec<u8> = (0..code.len() / 2)
        .map(|i| u8::from_str_radix(&code[i * 2..i * 2 + 2], 16))
        .collect::<Result<_, _>>()
        .ok()?;
    let (key, rest) = bytes.split_first()?;
    String::from_utf8(rest.iter().map(|b| b ^ key).collect()).ok()
}

const PRIVACY: &[&str] =
    &["privacy", "dpo", "gdpr", "dataprotection", "datenschutz", "rpd", "dsar", "personaldata"];
const GENERAL: &[&str] = &[
    "info",
    "support",
    "supporto",
    "contact",
    "contatti",
    "assistenza",
    "help",
    "hello",
    "legal",
    "customercare",
    "customerservice",
    "servizioclienti",
];
/// Autorità di controllo, citate in quasi tutte le informative.
const REGULATORS: &[&str] =
    &["gpdp.it", "garanteprivacy.it", "pec.gpdp.it", "cnil.fr", "dataprotection.ie", "aepd.es", "ico.org.uk"];

/// 3: indirizzo privacy dello stesso sito. 2: privacy su un altro dominio. 1: contatto generico.
fn score(email: &str, site_key: &str) -> Option<u8> {
    let (local, domain) = email.split_once('@')?;
    let domain = registrable(domain);
    if REGULATORS.contains(&domain.as_str()) || domain.starts_with("example.") {
        return None;
    }
    let brand = |d: &str| registrable(d).split('.').next().unwrap_or_default().to_string();
    let same = domain == registrable(site_key);
    let related = same || brand(&domain) == brand(site_key);
    let compact: String = local.chars().filter(char::is_ascii_alphanumeric).collect();
    if PRIVACY.iter().any(|w| compact.contains(w)) {
        return Some(if same { 3 } else { 2 });
    }
    (related && GENERAL.iter().any(|w| compact.starts_with(w))).then_some(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faults_of_the_site_are_not_confused_with_blocks() {
        let of = |s, b: &str| classify(&Ok((s, b.to_string())));
        assert_eq!(of(403, "error code: 1014"), Health::Broken(1014));
        assert_eq!(of(403, "<h1>Error 1014</h1>"), Health::Broken(1014));
        assert_eq!(of(403, "error code: 1020"), Health::Unknown);
        assert_eq!(of(403, "captcha"), Health::Unknown);
        assert_eq!(of(502, ""), Health::Broken(502));
        assert_eq!(of(404, ""), Health::Missing);
        assert_eq!(of(200, "error 1014"), Health::Works);
        assert_eq!(classify(&Err(NetError::Timeout)), Health::Unreachable);
    }

    #[test]
    fn addresses_even_when_protected() {
        let key = 0x2au8;
        let hidden: String = std::iter::once(key)
            .chain("dpo@sito.it".bytes().map(|b| b ^ key))
            .map(|b| format!("{b:02x}"))
            .collect();
        let html = format!(
            "<a href='mailto:privacy%40esempio.it?subject=x'>x</a> info [at] no legal[at]esempio.it. \
            <a data-cfemail=\"{hidden}\">x</a> aiuto&#64;esempio.it logo@2x.png"
        );
        let list = emails(&html);
        for want in ["privacy@esempio.it", "dpo@sito.it", "legal@esempio.it", "aiuto@esempio.it"] {
            assert!(list.iter().any(|e| e == want), "{want} in {list:?}");
        }
    }

    #[test]
    fn only_the_right_addresses_are_sure() {
        assert_eq!(score("privacy@esempio.it", "esempio.it"), Some(3));
        assert_eq!(score("data.protection@mail.esempio.it", "esempio.it"), Some(3));
        assert_eq!(score("privacy@esempio.com", "esempio.it"), Some(2));
        assert_eq!(score("dpo@consulente.it", "esempio.it"), Some(2));
        assert_eq!(score("info@esempio.it", "esempio.it"), Some(1));
        assert_eq!(score("info@altro.it", "esempio.it"), None);
        assert_eq!(score("protocollo@gpdp.it", "esempio.it"), None);
        assert_eq!(score("dpo@gpdp.it", "esempio.it"), None);
        assert_eq!(score("stampa@esempio.it", "esempio.it"), None);
    }

    #[test]
    fn relays() {
        assert!(is_relay("mail.vresp.com") && is_relay("vresp.com"));
        assert!(!is_relay("esempio.it"));
    }

    #[test]
    fn policy_before_cookies() {
        let html = "<a href='/cookie-privacy'>C</a><a class=x href=\"/it/privacy-policy?a=1&amp;b=2#x\">P</a>\
            <a href='/chi'>Informativa <b>Privacy</b></a><a href='javascript:privacy()'>x</a>";
        let links = policy_links(html, &Url::parse("https://esempio.it/").unwrap());
        assert_eq!(links[0].as_str(), "https://esempio.it/it/privacy-policy?a=1&b=2");
        assert_eq!(links.len(), 3);
    }
}
