//! Scheda ricostruita: cosa può sapere della persona chi la cerca online.
//!
//! Parte solo da ciò che la persona ha dimostrato essere suo: email verificate e profili
//! confermati. Di un profilo non confermato si riporta l'esistenza, mai il contenuto.
//! Delle violazioni si conoscono i tipi di dato usciti, non i valori. Il risultato resta in memoria.

use std::collections::BTreeSet;
use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::breaches::Breach;
use crate::net::{Net, Request, encode};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Field {
    Name,
    Phone,
    Address,
    City,
    Birth,
    Study,
    Work,
    Photo,
    Document,
}

impl Field {
    pub const ALL: [Field; 9] = [
        Field::Name,
        Field::Phone,
        Field::Address,
        Field::City,
        Field::Birth,
        Field::Study,
        Field::Work,
        Field::Photo,
        Field::Document,
    ];

    /// Campo a cui appartiene un tipo di dato dichiarato da una violazione.
    pub fn of_class(class: &str) -> Option<Field> {
        let c = class.to_ascii_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| c.contains(w));
        Some(match () {
            () if has(&["government", "passport", "social security", "credit card", "driver"]) => {
                Field::Document
            }
            () if has(&["phone number"]) => Field::Phone,
            () if has(&["physical address"]) => Field::Address,
            () if has(&["geographic location"]) => Field::City,
            () if c == "ages" || has(&["dates of birth", "years of birth", "age group"]) => Field::Birth,
            () if has(&["education", "school"]) => Field::Study,
            () if has(&["job", "employer", "occupation"]) => Field::Work,
            () if has(&["photo", "avatar"]) => Field::Photo,
            () if c == "names" => Field::Name,
            () => return None,
        })
    }
}

/// Un valore leggibile da chiunque in un profilo confermato.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Public {
    pub field: Field,
    pub value: String,
    pub site: &'static str,
    pub url: String,
    /// Anno dell'ultimo aggiornamento del profilo, se il sito lo dice.
    pub year: Option<String>,
}

/// Un dato uscito in una violazione: il valore non è noto a Prospicio.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leak {
    pub field: Field,
    pub title: String,
    pub year: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub site: &'static str,
    pub username: String,
    pub url: String,
    pub proven: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dossier {
    pub public: Vec<Public>,
    pub leaks: Vec<Leak>,
    pub profiles: Vec<Profile>,
    /// `false` se l'elenco delle violazioni non ha risposto: l'assenza di fughe non è una conferma.
    pub leaks_known: bool,
    /// Siti che non hanno risposto: per loro "non rilevato" non è una conferma.
    pub silent: Vec<&'static str>,
    /// Codice da mettere in un profilo per dimostrare che è proprio.
    pub code: String,
}

impl Dossier {
    pub fn exposed(&self) -> usize {
        let fields: BTreeSet<Field> =
            self.public.iter().map(|p| p.field).chain(self.leaks.iter().map(|l| l.field)).collect();
        fields.len()
    }
}

struct Provider {
    site: &'static str,
    api: &'static str,
    page: &'static str,
    /// Presente solo se il profilo esiste.
    id: &'static str,
    name: &'static str,
    city: &'static str,
    work: &'static str,
    email: &'static str,
    bio: &'static str,
    updated: &'static str,
}

const NONE: &str = "/-";

/// Solo API pubbliche e documentate, senza chiave.
const PROVIDERS: &[Provider] = &[
    Provider {
        site: "GitHub",
        api: "https://api.github.com/users/{u}",
        page: "https://github.com/{u}",
        id: "/id",
        name: "/name",
        city: "/location",
        work: "/company",
        email: "/email",
        bio: "/bio",
        updated: "/updated_at",
    },
    Provider {
        site: "GitLab",
        api: "https://gitlab.com/api/v4/users?username={u}",
        page: "https://gitlab.com/{u}",
        id: "/0/id",
        name: "/0/name",
        city: NONE,
        work: NONE,
        email: "/0/public_email",
        bio: NONE,
        updated: NONE,
    },
    Provider {
        site: "Codeberg",
        api: "https://codeberg.org/api/v1/users/{u}",
        page: "https://codeberg.org/{u}",
        id: "/id",
        name: "/full_name",
        city: "/location",
        work: NONE,
        email: "/email",
        bio: "/description",
        updated: NONE,
    },
    Provider {
        site: "Keybase",
        api: "https://keybase.io/_/api/1.0/user/lookup.json?usernames={u}&fields=profile,basics,proofs_summary",
        page: "https://keybase.io/{u}",
        id: "/them/0/id",
        name: "/them/0/profile/full_name",
        city: "/them/0/profile/location",
        work: NONE,
        email: NONE,
        bio: "/them/0/profile/bio",
        updated: NONE,
    },
    Provider {
        site: "Bluesky",
        api: "https://public.api.bsky.app/xrpc/app.bsky.actor.getProfile?actor={u}.bsky.social",
        page: "https://bsky.app/profile/{u}.bsky.social",
        id: "/did",
        name: "/displayName",
        city: NONE,
        work: NONE,
        email: NONE,
        bio: "/description",
        updated: NONE,
    },
    Provider {
        site: "Mastodon",
        api: "https://mastodon.social/api/v1/accounts/lookup?acct={u}",
        page: "https://mastodon.social/@{u}",
        id: "/id",
        name: "/display_name",
        city: NONE,
        work: NONE,
        email: NONE,
        bio: "/note",
        updated: NONE,
    },
    Provider {
        site: "Chess.com",
        api: "https://api.chess.com/pub/player/{u}",
        page: "https://www.chess.com/member/{u}",
        id: "/player_id",
        name: "/name",
        city: "/location",
        work: NONE,
        email: NONE,
        bio: NONE,
        updated: NONE,
    },
    Provider {
        site: "Lichess",
        api: "https://lichess.org/api/user/{u}",
        page: "https://lichess.org/@/{u}",
        id: "/id",
        name: "/profile/realName",
        city: "/profile/location",
        work: NONE,
        email: NONE,
        bio: "/profile/bio",
        updated: NONE,
    },
    Provider {
        site: "DEV",
        api: "https://dev.to/api/users/by_username?url={u}",
        page: "https://dev.to/{u}",
        id: "/id",
        name: "/name",
        city: "/location",
        work: NONE,
        email: NONE,
        bio: "/summary",
        updated: NONE,
    },
];

fn field(v: &Value, path: &str) -> Option<String> {
    let text = strip_tags(v.pointer(path)?.as_str()?);
    let text: String = text.chars().filter(|c| !c.is_control()).take(200).collect();
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(text)
}

fn strip_tags(html: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in html.chars() {
        match c {
            '<' => inside = true,
            '>' if inside => {
                inside = false;
                out.push(' ');
            }
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn same_link(a: &str, b: &str) -> bool {
    let clean = |s: &str| {
        let s = s.to_lowercase();
        let s = s.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.");
        s.trim_end_matches('/').to_string()
    };
    clean(a) == clean(b)
}

/// Sito e username a cui porta un indirizzo, se è un profilo di un sito conosciuto.
fn handle_of(url: &str) -> Option<(usize, String)> {
    let bare = |s: &str| {
        let s = s.trim_start_matches("https://").trim_start_matches("http://");
        s.trim_start_matches("www.").trim_end_matches('/').to_string()
    };
    let url = bare(url);
    PROVIDERS.iter().enumerate().find_map(|(n, p)| {
        let page = bare(p.page);
        let (head, tail) = page.split_once("{u}")?;
        let start = url.get(..head.len()).filter(|s| s.eq_ignore_ascii_case(head))?;
        let user = url[start.len()..].strip_suffix(tail)?;
        let valid = !user.is_empty() && user.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
        valid.then(|| (n, user.to_string()))
    })
}

/// Account che Keybase ha verificato come della stessa persona.
fn keybase_links(body: &str) -> Vec<String> {
    let v: Value = serde_json::from_str(body).unwrap_or_default();
    let groups = v.pointer("/them/0/proofs_summary/by_presentation_group").and_then(Value::as_object);
    let proofs = groups.into_iter().flat_map(|g| g.values()).filter_map(Value::as_array).flatten();
    proofs.filter(|p| p["state"] == 1).filter_map(|p| field(p, "/service_url")).collect()
}

/// Account a cui GitHub attribuisce i commit pubblici fatti con questa email.
fn github_profiles(body: &str, email: &str) -> Vec<String> {
    let v: Value = serde_json::from_str(body).unwrap_or_default();
    let mut out = Vec::new();
    for i in v["items"].as_array().into_iter().flatten() {
        let exact = field(i, "/commit/author/email").is_some_and(|e| e.eq_ignore_ascii_case(email));
        // Un segnaposto di GitHub per le email senza account.
        let login = field(i, "/author/login").filter(|l| exact && l != "invalid-email-address");
        let url = login.map(|l| format!("https://github.com/{l}"));
        out.extend(url.filter(|u| !out.contains(u)));
    }
    out
}

/// Chiave con cui si ricorda un profilo già confermato.
pub fn proof_key(site: &str, username: &str) -> String {
    format!("{site}:{}", username.to_lowercase())
}

pub struct Known<'a> {
    pub emails: &'a [String],
    /// Profili che un Gravatar di un'email verificata dichiara propri.
    pub linked: &'a [String],
    pub proofs: &'a [String],
    pub code: &'a str,
}

/// Legge la risposta di un sito. Senza una prova di proprietà non ne riporta il contenuto.
fn read(p: &Provider, username: &str, body: &str, known: &Known) -> Option<(Profile, Vec<Public>)> {
    let v: Value = serde_json::from_str(body).ok()?;
    if v.pointer(p.id).is_none_or(Value::is_null) {
        return None;
    }
    let url = p.page.replace("{u}", username);
    let email = field(&v, p.email).map(|e| e.to_lowercase());
    let proven = email.is_some_and(|e| known.emails.contains(&e))
        || known.linked.iter().any(|l| same_link(l, &url))
        || known.proofs.contains(&proof_key(p.site, username))
        || (known.code.len() > 12 && body.contains(known.code));
    let profile = Profile { site: p.site, username: username.into(), url: url.clone(), proven };
    let mut out = Vec::new();
    if proven {
        let year = field(&v, p.updated).map(|d| d.chars().take(4).collect::<String>());
        let mut add = |field, value: Option<String>| {
            if let Some(value) = value.filter(|v| !v.contains(known.code)) {
                out.push(Public { field, value, site: p.site, url: url.clone(), year: year.clone() });
            }
        };
        add(Field::Name, field(&v, p.name));
        add(Field::City, field(&v, p.city));
        add(Field::Work, field(&v, p.work));
        for (f, value) in field(&v, p.bio).map(|b| from_bio(&b)).unwrap_or_default() {
            add(f, Some(value));
        }
    }
    Some((profile, out))
}

/// Dati scritti a mano nella presentazione: telefono, anno di nascita e studi.
fn from_bio(bio: &str) -> Vec<(Field, String)> {
    let mut out = Vec::new();
    let mut run = String::new();
    for c in bio.chars().chain(['|']) {
        if c.is_ascii_digit() || (c == '+' && run.is_empty()) || (" .-/".contains(c) && !run.is_empty()) {
            run.push(c);
            continue;
        }
        let number: String = run.chars().filter(|c| c.is_ascii_digit() || *c == '+').collect();
        let mobile = number.len() == 10 && number.starts_with('3');
        if mobile || (number.starts_with('+') && (10..=16).contains(&number.len())) {
            out.push((Field::Phone, number));
        }
        run.clear();
    }
    for part in bio.split(['.', ',', ';', '|', '•', '·', '–']).map(str::trim) {
        let low = part.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| low.contains(w));
        if has(&["classe 19", "classe 20", "nato nel", "nata nel", "born in 19", "born in 20"]) {
            out.push((Field::Birth, part.to_string()));
        } else if has(&["universit", "liceo", "politecnico", "studente", "laurea", "student", "phd"]) {
            out.push((Field::Study, part.to_string()));
        }
    }
    out
}

async fn body(net: &Net, url: &str) -> Option<(u16, String)> {
    let headers = vec![("accept", "application/json".to_string())];
    let request = Request { url, headers, limit: Some(4 * 1024 * 1024), ..Request::default() };
    let reply = net.send(request).await.ok()?;
    Some((reply.status, String::from_utf8_lossy(&reply.body).into_owned()))
}

/// Profilo Gravatar dell'email: si invia solo la sua impronta SHA-256.
fn gravatar(body: &str) -> (Vec<Public>, Vec<String>) {
    let Ok(v) = serde_json::from_str::<Value>(body) else { return Default::default() };
    let url = field(&v, "/profile_url").unwrap_or_else(|| "https://gravatar.com/".into());
    let mut out = Vec::new();
    let mut add = |f, value: Option<String>| {
        if let Some(value) = value {
            out.push(Public { field: f, value, site: "Gravatar", url: url.clone(), year: None });
        }
    };
    add(Field::Name, field(&v, "/display_name"));
    add(Field::City, field(&v, "/location"));
    let work = [field(&v, "/job_title"), field(&v, "/company")];
    let work = work.into_iter().flatten().collect::<Vec<_>>().join(", ");
    add(Field::Work, (!work.is_empty()).then_some(work));
    for (f, value) in field(&v, "/description").map(|b| from_bio(&b)).unwrap_or_default() {
        add(f, Some(value));
    }
    let accounts = v.pointer("/verified_accounts").and_then(Value::as_array);
    let linked = accounts.into_iter().flatten().filter_map(|a| field(a, "/url")).collect();
    (out, linked)
}

#[derive(Deserialize)]
struct XonBreach {
    breach: String,
    #[serde(default)]
    xposed_date: Value,
    #[serde(default)]
    xposed_data: String,
}

/// Violazioni da XposedOrNot. `None` se la risposta non è leggibile.
fn xposed(body: &str) -> Option<Vec<Leak>> {
    let v: Value = serde_json::from_str(body).ok()?;
    let v = v.as_object()?;
    if !v.contains_key("ExposedBreaches") {
        // Così risponde a volte per un'email mai comparsa.
        return v.get("Error").and_then(Value::as_str).filter(|e| *e == "Not found").map(|_| Vec::new());
    }
    let Some(list) = v["ExposedBreaches"].get("breaches_details") else { return Some(Vec::new()) };
    let list: Vec<XonBreach> = serde_json::from_value(list.clone()).ok()?;
    let mut out = Vec::new();
    for b in list {
        let year = match &b.xposed_date {
            Value::String(s) => s.chars().take(4).collect(),
            other => other.to_string(),
        };
        let classes: Vec<&str> = b.xposed_data.split(';').map(str::trim).collect();
        out.extend(leaks(&b.breach, &year, &classes));
    }
    Some(out)
}

fn leaks(title: &str, year: &str, classes: &[&str]) -> Vec<Leak> {
    let fields: BTreeSet<Field> = classes.iter().filter_map(|c| Field::of_class(c)).collect();
    fields.into_iter().map(|field| Leak { field, title: title.into(), year: year.into() }).collect()
}

/// Le violazioni già trovate con Have I Been Pwned.
pub fn from_breach(b: &Breach) -> Vec<Leak> {
    let classes: Vec<&str> = b.classes.iter().map(String::as_str).collect();
    leaks(&b.title, b.date.get(..4).unwrap_or_default(), &classes)
}

pub struct Start {
    /// Solo email verificate.
    pub emails: Vec<String>,
    pub usernames: Vec<String>,
    pub proofs: Vec<String>,
    pub code: String,
    pub leaks: Vec<Leak>,
}

pub async fn rebuild(net: &Net, start: Start) -> Dossier {
    let mut d = Dossier { leaks: start.leaks, leaks_known: true, code: start.code, ..Dossier::default() };
    let mut linked = Vec::new();
    for (n, email) in start.emails.iter().enumerate() {
        let hash: String = Sha256::digest(email.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        if let Some((200, text)) = body(net, &format!("https://api.gravatar.com/v3/profiles/{hash}")).await {
            let (public, links) = gravatar(&text);
            d.public.extend(public);
            linked.extend(links);
        }
        let url =
            format!("https://api.github.com/search/commits?q=author-email%3A{}&per_page=5", encode(email));
        match body(net, &url).await {
            Some((200, text)) => linked.extend(github_profiles(&text, email)),
            // 422: nessun account usa questa email.
            Some((422, _)) => {}
            _ => d.silent.push("GitHub"),
        }
        if n > 0 {
            // Il servizio gratuito ammette due richieste al secondo.
            tokio::time::sleep(Duration::from_millis(700)).await;
        }
        let url = format!("https://api.xposedornot.com/v1/breach-analytics?email={}", encode(email));
        let found = match body(net, &url).await {
            Some((200 | 404, text)) => xposed(&text),
            _ => None,
        };
        d.leaks_known &= found.is_some();
        d.leaks.extend(found.unwrap_or_default());
    }
    let code = d.code.clone();
    let mut asks: Vec<(usize, String)> = Vec::new();
    for n in 0..PROVIDERS.len() {
        asks.extend(start.usernames.iter().map(|u| (n, u.clone())));
    }
    let typed = asks.clone();
    asks.extend(linked.iter().filter_map(|l| handle_of(l)));
    let mut replies: Vec<(usize, String, String)> = Vec::new();
    let mut done = BTreeSet::new();
    // Ogni giro può scoprire altri profili della stessa persona.
    for _ in 0..3 {
        asks.retain(|(n, u)| done.insert((*n, u.to_lowercase())));
        if asks.is_empty() {
            break;
        }
        let jobs = PROVIDERS.iter().enumerate().map(|(n, p)| {
            let mine = asks.iter().filter(move |a| a.0 == n);
            async move {
                let mut out = Vec::new();
                for (_, u) in mine {
                    out.push((n, u.clone(), body(net, &p.api.replace("{u}", &encode(u))).await));
                }
                out
            }
        });
        let round = join_all(jobs).await;
        asks.clear();
        for (n, u, reply) in round.into_iter().flatten() {
            let p = &PROVIDERS[n];
            match reply {
                Some((200, text)) => {
                    let known =
                        Known { emails: &start.emails, linked: &linked, proofs: &start.proofs, code: &code };
                    if p.site == "Keybase" && read(p, &u, &text, &known).is_some_and(|(x, _)| x.proven) {
                        let links = keybase_links(&text);
                        asks.extend(links.iter().filter_map(|l| handle_of(l)));
                        linked.extend(links);
                    }
                    replies.push((n, u, text));
                }
                // Bluesky risponde 400 quando il profilo non esiste.
                Some((400 | 404 | 410, _)) => {}
                _ if !d.silent.contains(&p.site) => d.silent.push(p.site),
                _ => {}
            }
        }
    }
    let known = Known { emails: &start.emails, linked: &linked, proofs: &start.proofs, code: &code };
    for (n, u, text) in replies {
        let Some((profile, public)) = read(&PROVIDERS[n], &u, &text, &known) else { continue };
        // Un profilo trovato da Prospicio e non provato è di un estraneo: non se ne parla.
        if profile.proven || typed.contains(&(n, u)) {
            d.profiles.push(profile);
            d.public.extend(public);
        }
    }
    tidy(&mut d);
    d
}

async fn join_all<F: Future>(jobs: impl Iterator<Item = F>) -> Vec<F::Output> {
    let mut jobs: Vec<_> = jobs.map(|j| (Box::pin(j), None)).collect();
    std::future::poll_fn(|cx| {
        let mut ready = true;
        for (job, out) in &mut jobs {
            if out.is_none() {
                match job.as_mut().poll(cx) {
                    std::task::Poll::Ready(v) => *out = Some(v),
                    std::task::Poll::Pending => ready = false,
                }
            }
        }
        if ready { std::task::Poll::Ready(()) } else { std::task::Poll::Pending }
    })
    .await;
    jobs.into_iter().filter_map(|(_, out)| out).collect()
}

/// Toglie i doppioni tra fonti diverse e mette davanti le violazioni recenti.
fn tidy(d: &mut Dossier) {
    let plain = |s: &str| s.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_lowercase();
    let mut seen = BTreeSet::new();
    d.leaks.retain(|l| seen.insert((l.field, plain(&l.title))));
    d.leaks.sort_by(|a, b| b.year.cmp(&a.year).then_with(|| a.title.cmp(&b.title)));
    let mut seen = BTreeSet::new();
    d.public.retain(|p| seen.insert((p.field, p.value.to_lowercase(), p.site)));
    d.profiles.sort_by_key(|p| (p.proven, p.site));
}

#[cfg(test)]
mod tests {
    use super::*;

    const GITHUB: &str = r#"{"id":1,"name":"Maria Rossi","location":"Bari","company":"Bottega","email":null,
        "bio":"Classe 1990, studentessa al Politecnico. Tel 333 1234567","updated_at":"2019-02-03T00:00:00Z"}"#;

    fn known<'a>(emails: &'a [String], linked: &'a [String], proofs: &'a [String]) -> Known<'a> {
        Known { emails, linked, proofs, code: "prospicio-0a1b2c3d" }
    }

    #[test]
    fn nothing_is_read_from_a_profile_that_is_not_proven() {
        let (profile, public) = read(&PROVIDERS[0], "maria", GITHUB, &known(&[], &[], &[])).unwrap();
        assert!(!profile.proven && public.is_empty());
        // Un'email di altri nel profilo non è una prova.
        let other = GITHUB.replace("\"email\":null", "\"email\":\"altra@esempio.it\"");
        let mine = ["maria@esempio.it".to_string()];
        assert!(!read(&PROVIDERS[0], "maria", &other, &known(&mine, &[], &[])).unwrap().0.proven);
        assert!(read(&PROVIDERS[0], "maria", r#"{"message":"Not Found"}"#, &known(&[], &[], &[])).is_none());
    }

    #[test]
    fn every_kind_of_proof_opens_the_profile() {
        let mine = ["maria@esempio.it".to_string()];
        let with_email = GITHUB.replace("\"email\":null", "\"email\":\"Maria@esempio.it\"");
        let with_code = GITHUB.replace("Tel", "prospicio-0a1b2c3d. Tel");
        let link = ["http://www.github.com/Maria/".to_string()];
        let proof = [proof_key("GitHub", "Maria")];
        for (body, k) in [
            (with_email.as_str(), known(&mine, &[], &[])),
            (with_code.as_str(), known(&[], &[], &[])),
            (GITHUB, known(&[], &link, &[])),
            (GITHUB, known(&[], &[], &proof)),
        ] {
            let (profile, public) = read(&PROVIDERS[0], "maria", body, &k).unwrap();
            assert!(profile.proven);
            let get = |f| public.iter().find(|p| p.field == f).map(|p| p.value.as_str());
            assert_eq!(get(Field::Name), Some("Maria Rossi"));
            assert_eq!(get(Field::City), Some("Bari"));
            assert_eq!(get(Field::Work), Some("Bottega"));
            assert_eq!(get(Field::Phone), Some("3331234567"));
            assert_eq!(get(Field::Birth), Some("Classe 1990"));
            assert_eq!(get(Field::Study), Some("studentessa al Politecnico"));
            assert_eq!(public[0].year.as_deref(), Some("2019"));
        }
    }

    #[test]
    fn leaks_say_what_came_out_and_when() {
        let text = r#"{"ExposedBreaches":{"breaches_details":[
            {"breach":"Negozio","xposed_date":"2021","xposed_data":"Email addresses;Phone numbers;Dates of birth;"},
            {"breach":"Forum","xposed_date":2018,"xposed_data":"Names;Private messages"}]}}"#;
        let l = xposed(text).unwrap();
        assert_eq!(l.len(), 3);
        assert!(l.contains(&Leak { field: Field::Phone, title: "Negozio".into(), year: "2021".into() }));
        assert!(l.contains(&Leak { field: Field::Name, title: "Forum".into(), year: "2018".into() }));
        assert_eq!(xposed(r#"{"ExposedBreaches":null}"#), Some(vec![]));
        assert_eq!(xposed(r#"{"detail":"rate limit"}"#), None);
        assert_eq!(Field::of_class("Private messages"), None);
        assert_eq!(Field::of_class("Spoken languages"), None);
        assert_eq!(Field::of_class("Ages"), Some(Field::Birth));
        assert_eq!(Field::of_class("Partial credit card data"), Some(Field::Document));
    }

    #[test]
    fn proven_links_lead_to_other_profiles() {
        let name = |url| handle_of(url).map(|(n, u)| (PROVIDERS[n].site, u));
        assert_eq!(name("https://github.com/maria"), Some(("GitHub", "maria".into())));
        assert_eq!(name("http://www.GitHub.com/Maria/"), Some(("GitHub", "Maria".into())));
        assert_eq!(name("https://mastodon.social/@maria"), Some(("Mastodon", "maria".into())));
        assert_eq!(name("https://bsky.app/profile/maria.bsky.social"), Some(("Bluesky", "maria".into())));
        assert_eq!(name("https://github.com/maria/progetto"), None);
        assert_eq!(name("https://github.com/"), None);
        assert_eq!(name("https://altro.example/è"), None);
        let text = r#"{"them":[{"proofs_summary":{"by_presentation_group":{
            "github":[{"state":1,"service_url":"https://github.com/maria"}],
            "reddit":[{"state":2,"service_url":"https://reddit.com/user/altra"}]}}}]}"#;
        assert_eq!(keybase_links(text), ["https://github.com/maria"]);
        let commit = |email: &str, login: &str| {
            format!(r#"{{"commit":{{"author":{{"email":"{email}"}}}},"author":{{"login":"{login}"}}}}"#)
        };
        let items = [
            commit("Maria@esempio.it", "maria"),
            commit("maria@esempio.it", "maria"),
            commit("altra@esempio.it", "altra"),
            commit("maria@esempio.it", "invalid-email-address"),
        ];
        let text = format!(r#"{{"items":[{}]}}"#, items.join(","));
        assert_eq!(github_profiles(&text, "maria@esempio.it"), ["https://github.com/maria"]);
        assert!(github_profiles("errore", "maria@esempio.it").is_empty());
    }

    #[test]
    fn gravatar_gives_values_and_links() {
        let text = r#"{"profile_url":"https://gravatar.com/x","display_name":"Maria","location":"","job_title":"Liutaia",
            "company":"Bottega","description":"","verified_accounts":[{"url":"https://github.com/maria"}]}"#;
        let (public, linked) = gravatar(text);
        assert_eq!(public.len(), 2);
        assert_eq!(public[1].value, "Liutaia, Bottega");
        assert_eq!(linked, ["https://github.com/maria"]);
    }
}
