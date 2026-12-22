//! `cargo run -p xtask -- data`: scarica le liste da commit fissati, le valida e le normalizza.
//! `cargo run --release -p xtask -- probe`: prova manuale sui siti reali. Legge gli username dallo
//! standard input, uno per riga, e misura i tempi. Usala solo con i tuoi.
//! `cargo run --release -p xtask -- contacts`: legge domini e mostra il contatto privacy trovato.

use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use prospicio_core::domain::{host_of, registrable, safe_https};
use prospicio_core::net::Net;
use prospicio_core::removal::catalog::{CatalogFile, Difficulty, Entry};
use prospicio_core::removal::contact::plan;
use prospicio_core::scan::{HostGate, Outcome, run_all};
use prospicio_core::sources::username::{self, Site, SitesFile};
use serde_json::Value;

const WMN_COMMIT: &str = "abcb19d6809f0e963e353819c571133b45b6a106";
const JDM_COMMIT: &str = "1badf091fc8db09f8ef3da63d938d18b4e98b8ce";
const SENSITIVE: &[&str] = &["xx NSFW xx", "dating", "health", "political"];
const MAX_NOTE: usize = 1200;

type Res<T> = Result<T, Box<dyn std::error::Error>>;

fn main() -> Res<()> {
    match std::env::args().nth(1).as_deref() {
        Some("data") => {}
        Some("probe") => return probe(),
        Some("contacts") => return contacts(),
        _ => return Err("uso: cargo run -p xtask -- data | probe | contacts".into()),
    }
    let wmn = download(&format!("WebBreacher/WhatsMyName/{WMN_COMMIT}/wmn-data.json"))?;
    let jdm = download(&format!("jdm-contrib/jdm/{JDM_COMMIT}/_data/sites.json"))?;
    usernames(&wmn)?;
    catalog(&jdm)
}

fn download(path: &str) -> Res<Value> {
    let url = format!("https://raw.githubusercontent.com/{path}");
    let out = Command::new("curl").args(["-sSfL", "--proto", "=https", &url]).output()?;
    if !out.status.success() {
        return Err(format!("{url}: {}", String::from_utf8_lossy(&out.stderr)).into());
    }
    Ok(serde_json::from_slice(&out.stdout)?)
}

fn save(name: &str, value: &impl serde::Serialize) -> Res<()> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data").join(name);
    let bytes = postcard::to_stdvec(value)?;
    println!("  {name}: {} KB", bytes.len() / 1024);
    Ok(std::fs::write(path, bytes)?)
}

fn text(v: &Value, key: &str) -> Option<String> {
    let clean: String =
        v[key].as_str()?.chars().filter(|c| !c.is_control() || *c == '\n').take(MAX_NOTE).collect();
    let clean = clean.trim().to_string();
    (!clean.is_empty()).then_some(clean)
}

fn usernames(data: &Value) -> Res<()> {
    let mut sites = Vec::new();
    let mut dropped = Vec::new();
    for s in data["sites"].as_array().ok_or("lista vuota")? {
        let raw = |k: &str| s[k].as_str().unwrap_or_default().to_string();
        let name = raw("name");
        // Le copie d'archivio sono tracce, non account: non hanno un titolare a cui chiedere la cancellazione.
        if raw("cat") == "archived" {
            dropped.push(format!("{name}: copia d'archivio"));
            continue;
        }
        if s["valid"] == Value::Bool(false) {
            dropped.push(format!("{name}: disattivato"));
            continue;
        }
        let check_url = raw("uri_check");
        let page_url = s["uri_pretty"].as_str().map_or_else(|| check_url.clone(), String::from);
        let sample = |u: &str| safe_https(&u.replace("{account}", "prova"));
        let (Some(_), Some(page)) = (sample(&check_url), sample(&page_url)) else {
            dropped.push(format!("{name}: indirizzo non HTTPS"));
            continue;
        };
        let post = s["post_body"].as_str().filter(|b| !b.is_empty()).map(String::from);
        if !check_url.contains("{account}") && !post.as_ref().is_some_and(|b| b.contains("{account}")) {
            dropped.push(format!("{name}: manca {{account}}"));
            continue;
        }
        let host = host_of(page.as_str()).ok_or("host")?;
        let headers = s["headers"].as_object().map_or_else(Vec::new, |h| {
            h.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect()
        });
        sites.push(Site {
            name,
            check_url,
            page_url,
            post,
            headers,
            found_code: s["e_code"].as_u64().unwrap_or(200) as u16,
            found_text: raw("e_string"),
            absent_code: s["m_code"].as_u64().unwrap_or(404) as u16,
            absent_text: raw("m_string"),
            strip: raw("strip_bad_char"),
            host,
            protected: s["protection"].as_array().is_some_and(|p| !p.is_empty()),
            sensitive: SENSITIVE.contains(&raw("cat").as_str()),
        });
    }
    println!("WhatsMyName: {} siti, {} scartati", sites.len(), dropped.len());
    dropped.iter().for_each(|d| println!("  - {d}"));
    save("whatsmyname.bin", &SitesFile { commit: WMN_COMMIT.into(), sites })
}

fn catalog(data: &Value) -> Res<()> {
    let mut entries = Vec::new();
    let mut dropped = 0;
    for s in data.as_array().ok_or("catalogo vuoto")? {
        let https = |k: &str| s[k].as_str().and_then(safe_https).map(String::from);
        let domains: Vec<String> =
            s["domains"].as_array().into_iter().flatten().filter_map(|d| host_of(d.as_str()?)).collect();
        let difficulty = match s["difficulty"].as_str() {
            Some("easy") => Difficulty::Easy,
            Some("medium") => Difficulty::Medium,
            Some("hard") => Difficulty::Hard,
            Some("limited") => Difficulty::Limited,
            _ => Difficulty::Impossible,
        };
        // Alcune voci usano "mailto:" come indirizzo della pagina: resta utile l'email.
        let email = s["email"]
            .as_str()
            .and_then(|e| prospicio_core::identity::normalize(prospicio_core::identity::Kind::Email, e));
        let url =
            https("url").or_else(|| email.as_ref().and(domains.first()).map(|d| format!("https://{d}/")));
        let (Some(url), Some(name), false) = (url, text(s, "name"), domains.is_empty()) else {
            dropped += 1;
            continue;
        };
        entries.push(Entry {
            name,
            url,
            url_it: https("url_it"),
            difficulty,
            notes: text(s, "notes"),
            notes_it: text(s, "notes_it"),
            email,
            domains,
        });
    }
    let main = |e: &Entry| registrable(&e.domains[0]);
    entries.sort_by_key(main);
    println!("JustDeleteMe: {} voci, {dropped} scartate", entries.len());
    save("justdeleteme.bin", &CatalogFile { commit: JDM_COMMIT.into(), entries })
}

/// Legge domini dallo standard input e mostra quale contatto privacy trova Prospicio.
fn contacts() -> Res<()> {
    let hosts: Vec<String> =
        std::io::stdin().lines().map_while(Result::ok).filter_map(|l| host_of(&l)).collect();
    let rt = tokio::runtime::Runtime::new()?;
    rt.block_on(async {
        let net = Net::new()?;
        for host in hosts {
            let (home, start) = (format!("https://{host}/"), Instant::now());
            let p = plan(&net, &host, &home, &home, None).await;
            let contact = p.contact.map_or("nessuno".into(), |c| {
                format!("{} ({})", c.email, if c.sure { "sicuro" } else { "da controllare" })
            });
            println!("{host}: {contact} · {:?} · {:.1?}", p.health, start.elapsed());
        }
        Ok(())
    })
}

fn probe() -> Res<()> {
    let names: Vec<String> =
        std::io::stdin().lines().map_while(Result::ok).filter(|l| !l.trim().is_empty()).collect();
    let rt = tokio::runtime::Runtime::new()?;
    rt.block_on(async {
        let net = Net::new()?;
        let gate = HostGate::default();
        let start = Instant::now();
        let results = Arc::new(Mutex::new(Vec::new()));
        let jobs = username::load()
            .into_iter()
            .filter(|s| !s.protected && !s.sensitive)
            .map(|site| {
                let (net, gate, names, results) = (net.clone(), gate.clone(), names.clone(), results.clone());
                async move {
                    let mut reliable = None;
                    for name in &names {
                        let outcome = site.check(&net, &gate, name, &mut reliable).await;
                        let line = (outcome, start.elapsed(), site.page(name));
                        results.lock().unwrap().push(line);
                    }
                }
            })
            .collect();
        run_all(jobs).await;
        let results = results.lock().unwrap();
        let count = |f: fn(&Outcome) -> bool| results.iter().filter(|r| f(&r.0)).count();
        results.iter().filter(|r| r.0 == Outcome::Found).for_each(|r| println!("{:>6.1?}  {}", r.1, r.2));
        println!(
            "{} controlli in {:.1?}: {} trovati, {} assenti, {} senza risposta",
            results.len(),
            start.elapsed(),
            count(|o| *o == Outcome::Found),
            count(|o| *o == Outcome::NotFound),
            count(|o| matches!(o, Outcome::Unverifiable(_))),
        );
        let mut why = std::collections::BTreeMap::new();
        for r in results.iter() {
            if let Outcome::Unverifiable(reason) = r.0 {
                *why.entry(format!("{reason:?}")).or_insert(0) += 1;
            }
        }
        println!("{why:?}");
        Ok(())
    })
}
