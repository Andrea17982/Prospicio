//! Domini normalizzati: servono a riunire in una riga lo stesso sito visto da fonti diverse.

use url::{Host, Url};

const SECOND_LEVEL: &[&str] = &["co", "com", "org", "net", "gov", "edu", "ac", "or", "ne", "go"];

/// Host in minuscolo e senza `www.`, solo per nomi di dominio (mai indirizzi IP).
pub fn host_of(text: &str) -> Option<String> {
    let text = text.trim();
    let url =
        if text.contains("://") { Url::parse(text) } else { Url::parse(&format!("https://{text}")) }.ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    match url.host()? {
        Host::Domain(d) if d.contains('.') => {
            let d = d.trim_end_matches('.');
            Some(d.strip_prefix("www.").unwrap_or(d).to_ascii_lowercase())
        }
        _ => None,
    }
}

/// Approssimazione del dominio registrabile, sufficiente a raggruppare i risultati.
pub fn registrable(host: &str) -> String {
    let labels: Vec<&str> = host.split('.').collect();
    let n = labels.len();
    let keep =
        if n >= 3 && labels[n - 1].len() == 2 && SECOND_LEVEL.contains(&labels[n - 2]) { 3 } else { 2 };
    labels[n.saturating_sub(keep)..].join(".")
}

/// Un indirizzo che si può aprire o contattare: `https`, con un vero nome di dominio.
pub fn safe_https(text: &str) -> Option<Url> {
    let url = Url::parse(text.trim()).ok()?;
    let host = match url.host()? {
        Host::Domain(d) => d.to_ascii_lowercase(),
        _ => return None,
    };
    let local = !host.contains('.')
        || [".local", ".localhost", ".internal", ".lan", ".home.arpa"].iter().any(|s| host.ends_with(s));
    (url.scheme() == "https" && !local && url.username().is_empty() && url.password().is_none())
        .then_some(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts() {
        assert_eq!(host_of("https://www.Esempio.IT/a?b"), Some("esempio.it".into()));
        assert_eq!(host_of("esempio.it/login"), Some("esempio.it".into()));
        assert_eq!(host_of("http://192.168.1.1/"), None);
        assert_eq!(host_of("android://abc@com.app/"), None);
        assert_eq!(registrable("mail.news.esempio.it"), "esempio.it");
        assert_eq!(registrable("shop.esempio.co.uk"), "esempio.co.uk");
    }

    #[test]
    fn only_public_https_links() {
        assert!(safe_https("https://esempio.it/x").is_some());
        for bad in [
            "http://esempio.it",
            "https://127.0.0.1/",
            "https://localhost/",
            "https://router.lan/",
            "https://esempio.it@altro.it/",
            "javascript:alert(1)",
            "file:///c:/x",
        ] {
            assert!(safe_https(bad).is_none(), "{bad}");
        }
    }
}
