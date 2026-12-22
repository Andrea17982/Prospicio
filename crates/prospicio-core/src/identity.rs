//! Dati inseriti dalla persona: tipi, riconoscimento e normalizzazione. Nessun limite di numero.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    Email,
    Username,
    Name,
    Nickname,
    Phone,
    City,
    Address,
    Site,
    Note,
}

impl Kind {
    pub const ALL: [Kind; 9] = [
        Kind::Email,
        Kind::Username,
        Kind::Name,
        Kind::Nickname,
        Kind::Phone,
        Kind::City,
        Kind::Address,
        Kind::Site,
        Kind::Note,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Kind::Email => "email",
            Kind::Username => "username",
            Kind::Name => "name",
            Kind::Nickname => "nickname",
            Kind::Phone => "phone",
            Kind::City => "city",
            Kind::Address => "address",
            Kind::Site => "site",
            Kind::Note => "note",
        }
    }

    pub fn from_key(key: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.key() == key)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub id: i64,
    pub kind: Kind,
    pub value: String,
    pub verified_at: Option<i64>,
}

fn is_email(v: &str) -> bool {
    let Some((local, domain)) = v.rsplit_once('@') else {
        return false;
    };
    !local.is_empty()
        && local.len() <= 64
        && !v.chars().any(|c| c.is_whitespace() || c.is_control() || "<>\"(),;:\\".contains(c))
        && !local.contains('@')
        && domain.contains('.')
        && domain.split('.').all(|l| {
            !l.is_empty() && !l.starts_with('-') && l.chars().all(|c| c.is_alphanumeric() || c == '-')
        })
}

fn is_username(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 64
        && v.chars().any(char::is_alphanumeric)
        && v.chars().all(|c| c.is_alphanumeric() || "._-~+".contains(c))
}

fn phone(v: &str) -> Option<String> {
    let clean: String = v.chars().filter(|c| !" .-/()".contains(*c)).collect();
    let digits = clean.strip_prefix('+').unwrap_or(&clean);
    ((6..=15).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit())).then_some(clean)
}

/// Valore pulito, oppure `None` se non è valido per quel tipo.
pub fn normalize(kind: Kind, raw: &str) -> Option<String> {
    let v = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if v.is_empty() || v.len() > 400 || v.chars().any(char::is_control) {
        return None;
    }
    match kind {
        Kind::Email => is_email(&v).then(|| v.to_lowercase()),
        Kind::Username => {
            let u = v.trim_start_matches('@');
            is_username(u).then(|| u.to_string())
        }
        Kind::Phone => phone(&v),
        Kind::Site => crate::domain::host_of(&v).map(|_| v),
        _ => Some(v),
    }
}

/// Riconosce email, telefono, nome o username in ciò che viene scritto o incollato.
pub fn detect(raw: &str) -> Option<(Kind, String)> {
    let v = raw.trim();
    let kind = if v.starts_with("https://") || v.starts_with("http://") {
        Kind::Site
    } else if v.find('@').is_some_and(|i| i > 0) {
        Kind::Email
    } else if phone(v).is_some() && (v.starts_with('+') || v.contains(' ') || v.len() >= 9) {
        Kind::Phone
    } else if v.split_whitespace().count() > 1 {
        Kind::Name
    } else {
        Kind::Username
    };
    normalize(kind, v).map(|v| (kind, v))
}

/// Divide un testo incollato in più dati. Restituisce anche le voci non riconosciute.
pub fn parse_many(text: &str, forced: Option<Kind>) -> (Vec<(Kind, String)>, Vec<String>) {
    let (mut ok, mut bad) = (Vec::new(), Vec::new());
    for part in text.split(['\n', '\r', ',', ';', '\t']).map(str::trim) {
        if part.is_empty() {
            continue;
        }
        let item = match forced {
            Some(kind) => normalize(kind, part).map(|v| (kind, v)),
            None => detect(part),
        };
        match item {
            Some(item) if ok.contains(&item) => {}
            Some(item) => ok.push(item),
            None => bad.push(part.to_string()),
        }
    }
    (ok, bad)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_what_was_typed() {
        let kinds = |t| parse_many(t, None).0.into_iter().map(|i| i.0).collect::<Vec<_>>();
        assert_eq!(
            kinds("Prova@Esempio.it, prova_1; Maria Rossi\n+39 333 1234567"),
            [Kind::Email, Kind::Username, Kind::Name, Kind::Phone]
        );
        assert_eq!(detect("@prova"), Some((Kind::Username, "prova".into())));
        assert_eq!(detect("Prova@Esempio.it"), Some((Kind::Email, "prova@esempio.it".into())));
    }

    #[test]
    fn rejects_injection() {
        for bad in ["a/b", "a\"b", "a?b=c", "a&b"] {
            assert_eq!(normalize(Kind::Username, bad), None, "{bad}");
        }
        assert_eq!(normalize(Kind::Email, "a@b"), None);
        assert_eq!(normalize(Kind::Email, "a@b@c.it"), None);
    }

    #[test]
    fn no_limit_on_how_many() {
        let text = (0..500).map(|i| format!("prova{i}@esempio.it")).collect::<Vec<_>>().join("\n");
        assert_eq!(parse_many(&text, None).0.len(), 500);
    }
}
