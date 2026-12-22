//! Ricerche guidate: Prospicio prepara gli indirizzi, la persona li apre. Nessun risultato viene letto.

use crate::identity::{Identity, Kind};
use crate::net::encode;
use crate::sources::dossier::Field;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Search {
    pub query: String,
    pub url: String,
}

pub const ENGINES: [(&str, &str); 3] = [
    ("Google", "https://www.google.com/search?q="),
    ("Bing", "https://www.bing.com/search?q="),
    ("DuckDuckGo", "https://duckduckgo.com/?q="),
];

pub const GOOGLE_RESULTS_ABOUT_YOU: &str = "https://myactivity.google.com/results-about-you";
pub const GOOGLE_REMOVAL: &str = "https://support.google.com/websearch/troubleshooter/3111061";
pub const OPPOSITION_REGISTER: &str = "https://registrodelleopposizioni.it";
pub const GARANTE: &str =
    "https://www.garanteprivacy.it/home/diritti/come-agire-per-tutelare-i-tuoi-dati-personali";
/// Rubriche condivise: qui si chiede di togliere il proprio numero.
pub const PHONE_BOOKS: [(&str, &str); 3] = [
    ("Truecaller", "https://www.truecaller.com/unlisting"),
    ("Getcontact", "https://getcontact.com/manage"),
    ("Sync.me", "https://sync.me/unsubscribe/"),
];
pub const XPOSED_SITE: &str = "https://xposedornot.com/";
pub const HIBP_SITE: &str = "https://haveibeenpwned.com/";

fn phone_forms(p: &str) -> Vec<String> {
    let local = p.strip_prefix("+39").or_else(|| p.strip_prefix("0039")).unwrap_or(p);
    let mut forms = vec![local.to_string()];
    if local.len() == 10 && local.is_ascii() {
        forms.push(format!("{} {}", &local[..3], &local[3..]));
        forms.push(format!("+39{local}"));
    } else if p != local {
        forms.push(p.to_string());
    }
    forms
}

pub fn searches(identities: &[Identity], engine: usize) -> Vec<Search> {
    let of = |k: Kind| identities.iter().filter(move |i| i.kind == k).map(|i| i.value.replace('"', ""));
    let mut queries = Vec::new();
    for name in of(Kind::Name) {
        queries.push(format!("\"{name}\""));
        queries.extend(of(Kind::City).map(|c| format!("\"{name}\" \"{c}\"")));
        queries.extend(of(Kind::Username).map(|u| format!("\"{name}\" \"{u}\"")));
    }
    for p in of(Kind::Phone) {
        let forms: Vec<String> = phone_forms(&p).iter().map(|f| format!("\"{f}\"")).collect();
        queries.push(forms.join(" OR "));
    }
    for k in [Kind::Email, Kind::Username, Kind::Nickname, Kind::Address] {
        queries.extend(of(k).map(|v| format!("\"{v}\"")));
    }
    let base = ENGINES[engine.min(ENGINES.len() - 1)].1;
    queries.into_iter().map(|query| Search { url: format!("{base}{}", encode(&query)), query }).collect()
}

/// Ricerca da aprire a mano per un campo della scheda. `None` se mancano i dati per prepararla.
pub fn field_search(identities: &[Identity], field: Field, engine: usize) -> Option<Search> {
    let of = |k: Kind| identities.iter().find(|i| i.kind == k).map(|i| i.value.replace('"', ""));
    let name = || of(Kind::Name).map(|n| format!("\"{n}\""));
    let near = || {
        let city = of(Kind::City).map(|c| format!(" \"{c}\"")).unwrap_or_default();
        name().map(|n| n + &city)
    };
    let query = match field {
        Field::Phone => match of(Kind::Phone) {
            Some(p) => phone_forms(&p).iter().map(|f| format!("\"{f}\"")).collect::<Vec<_>>().join(" OR "),
            None => near()? + " telefono OR cellulare",
        },
        Field::Address => match of(Kind::Address) {
            Some(a) => format!("\"{a}\""),
            None => near()? + " indirizzo OR residenza",
        },
        Field::Name => format!("\"{}\"", of(Kind::Username).or_else(|| of(Kind::Email))?),
        Field::City => name()? + " residente OR abita OR vive",
        Field::Birth => name()? + " nato OR nata OR \"data di nascita\"",
        Field::Study => name()? + " università OR liceo OR laurea OR graduatoria",
        Field::Work => name()? + " curriculum OR linkedin",
        Field::Photo => name()? + " foto",
        Field::Document => name()? + " filetype:pdf",
    };
    let base = ENGINES[engine.min(ENGINES.len() - 1)].1;
    Some(Search { url: format!("{base}{}", encode(&query)), query })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_search_per_field() {
        let id = |kind, v: &str| Identity { id: 0, kind, value: v.into(), verified_at: None };
        let list = [id(Kind::Name, "Maria Rossi"), id(Kind::City, "Bari")];
        let q = |l: &[Identity], f| field_search(l, f, 0).map(|s| s.query);
        assert_eq!(q(&list, Field::Phone).as_deref(), Some("\"Maria Rossi\" \"Bari\" telefono OR cellulare"));
        assert_eq!(
            q(&[id(Kind::Phone, "3331234567")], Field::Phone).unwrap().split(" OR ").next(),
            Some("\"3331234567\"")
        );
        assert_eq!(q(&[], Field::Work), None);
    }

    #[test]
    fn prepares_quoted_queries() {
        let id = |kind, v: &str| Identity { id: 0, kind, value: v.into(), verified_at: None };
        let list = [id(Kind::Name, "Maria Rossi"), id(Kind::City, "Bari"), id(Kind::Phone, "+393331234567")];
        let s = searches(&list, 0);
        assert_eq!(s[0].query, "\"Maria Rossi\"");
        assert_eq!(s[1].query, "\"Maria Rossi\" \"Bari\"");
        assert_eq!(s[2].query, "\"3331234567\" OR \"333 1234567\" OR \"+393331234567\"");
        assert!(s.iter().all(|s| s.url.starts_with("https://www.google.com/search?q=%22")));
    }
}
