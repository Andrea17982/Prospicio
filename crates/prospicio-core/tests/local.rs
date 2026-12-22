//! Prove con un server locale. Il client di prova rifiuta qualunque host diverso da 127.0.0.1.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use prospicio_core::engine::{Command, Config, Event, Handle, Notice, Primary, Progress, Snapshot, start};
use prospicio_core::identity::Kind;
use prospicio_core::net::{Net, NetError, Request};
use prospicio_core::removal::cases::{Action, CaseKind, ClosedBy, State};
use prospicio_core::removal::contact::{Health, Plan, plan};
use prospicio_core::removal::send::one_click;
use prospicio_core::scan::{HostGate, Outcome, Reason, Signal, check};
use prospicio_core::sources::breaches::{Hibp, HibpError};
use prospicio_core::sources::mailbox::{Collector, Imap, MailError, unsubscribe_links};
use prospicio_core::sources::username::Site;
use prospicio_core::store::{Ownership, Store};
use prospicio_core::vault::{MemoryVault, Vault};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

const PASSWORD: &str = "PASSWORD-RICONOSCIBILE-7731";

/// Server HTTP minimo: il percorso decide la risposta. "vero" è l'unico nome registrato.
async fn server() -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let hits = Arc::new(AtomicUsize::new(0));
    let counter = hits.clone();
    tokio::spawn(async move {
        loop {
            let (mut s, _) = listener.accept().await.unwrap();
            let counter = counter.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 16384];
                let n = s.read(&mut buf).await.unwrap_or(0);
                counter.fetch_add(1, Ordering::SeqCst);
                let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                let path = req.split(' ').nth(1).unwrap_or("/").to_string();
                let real = path.ends_with("/vero");
                let (status, extra, body) = match path.split('/').nth(1).unwrap_or("") {
                    "sito" if real => ("200 OK", "", "<b>profile-header</b>".to_string()),
                    "sito" => ("404 Not Found", "", "Not found".to_string()),
                    "sempre" => ("200 OK", "", "profile-header".to_string()),
                    "blocco" => ("403 Forbidden", "", "captcha".to_string()),
                    "limite" => ("429 Too Many Requests", "", String::new()),
                    "sposta" => ("302 Found", "location: /sito/vero\r\n", String::new()),
                    "ambiguo" => ("200 OK", "", "profile-header Not found".to_string()),
                    "enorme" => ("200 OK", "", "x".repeat(2 * 1024 * 1024)),
                    "lento" => {
                        tokio::time::sleep(Duration::from_secs(20)).await;
                        ("200 OK", "", String::new())
                    }
                    "casa" => (
                        "200 OK",
                        "",
                        "<a href='/cookie-privacy'>Cookie</a><a href='/vecchia-informativa-privacy'>Privacy</a>"
                            .to_string(),
                    ),
                    "vecchia-informativa-privacy" => {
                        ("301 Moved Permanently", "location: /informativa\r\n", String::new())
                    }
                    "informativa" => (
                        "200 OK",
                        "",
                        "Scrivi a protocollo@gpdp.it, info@esempio.it o <a href='mailto:privacy@esempio.it'>qui</a>"
                            .to_string(),
                    ),
                    "rotto" => ("403 Forbidden", "", "error code: 1014".to_string()),
                    "breachedaccount" if req.contains("hibp-api-key: buona") => (
                        "200 OK",
                        "",
                        r#"[{"Name":"Es","Title":"Esempio","Domain":"esempio.it","BreachDate":"2020-01-02","DataClasses":["Email addresses"],"IsSensitive":false,"PwnCount":3}]"#.to_string(),
                    ),
                    "breachedaccount" => ("401 Unauthorized", "", String::new()),
                    "esci" if req.starts_with("POST") && req.ends_with("List-Unsubscribe=One-Click") => {
                        ("202 Accepted", "", String::new())
                    }
                    _ => ("500 Internal Server Error", "", String::new()),
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\n{extra}content-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                let _ = s.write_all(head.as_bytes()).await;
                let _ = s.write_all(body.as_bytes()).await;
            });
        }
    });
    (base, hits)
}

fn site(base: &str, name: &str) -> Site {
    Site {
        name: name.into(),
        check_url: format!("{base}/{name}/{{account}}"),
        page_url: format!("https://{name}.example.com/{{account}}"),
        post: None,
        headers: vec![],
        found_code: 200,
        found_text: "profile-header".into(),
        absent_code: 404,
        absent_text: "Not found".into(),
        strip: String::new(),
        host: format!("{name}.example.com"),
        protected: false,
        sensitive: false,
    }
}

#[tokio::test]
async fn recognition() {
    let (base, _) = server().await;
    let net = Net::loopback().unwrap();
    let gate = HostGate::default();
    let run = async |name: &str, user: &str| site(&base, name).check(&net, &gate, user, &mut None).await;
    assert_eq!(run("sito", "vero").await, Outcome::Found);
    assert_eq!(run("sito", "inventato").await, Outcome::NotFound);
    assert_eq!(run("sempre", "vero").await, Outcome::Unverifiable(Reason::Unreliable));
    assert_eq!(run("blocco", "vero").await, Outcome::Unverifiable(Reason::Blocked));
    assert_eq!(run("limite", "vero").await, Outcome::Unverifiable(Reason::RateLimited));
    assert_eq!(run("sposta", "vero").await, Outcome::Unverifiable(Reason::Unexpected));
    assert_eq!(run("ambiguo", "vero").await, Outcome::Unverifiable(Reason::Unexpected));
    assert_eq!(run("enorme", "vero").await, Outcome::Unverifiable(Reason::Unexpected));
    assert_eq!(run("lento", "vero").await, Outcome::Unverifiable(Reason::Timeout));
}

#[tokio::test]
async fn network_never_leaves_localhost_in_tests() {
    let net = Net::loopback().unwrap();
    for url in ["https://example.com/", "http://192.0.2.1/", "http://localhost/"] {
        let out = net.send(Request { url, ..Request::default() }).await;
        assert!(matches!(out, Err(NetError::Forbidden)), "{url}");
    }
    let real = Net::new().unwrap();
    let out = real.send(Request { url: "http://127.0.0.1:9/", ..Request::default() }).await;
    assert!(matches!(out, Err(NetError::Forbidden)), "in uso normale serve HTTPS");
}

#[tokio::test]
async fn truncated_answers_are_not_trusted_when_codes_match() {
    let (base, _) = server().await;
    let net = Net::loopback().unwrap();
    let url = format!("{base}/sempre/a");
    let signal = |text| Signal { status: 200, text };
    let request = Request { url: &url, limit: Some(14), ..Request::default() };
    assert_eq!(
        check(&net, request, &signal("profile"), &signal("Not found")).await.to_owned(),
        Outcome::Found
    );
    let request = Request { url: &url, limit: Some(10), ..Request::default() };
    let cut = check(&net, request, &signal("profile"), &signal("Not found")).await;
    assert_eq!(cut, Outcome::Unverifiable(Reason::Unexpected));
}

#[tokio::test]
async fn breaches_and_one_click() {
    let (base, _) = server().await;
    let net = Net::loopback().unwrap();
    let good = Hibp { net: &net, key: "buona", base: &base }.search("a@esempio.it").await.unwrap();
    assert_eq!((good[0].title.as_str(), good[0].classes.len()), ("Esempio", 1));
    let bad = Hibp { net: &net, key: "errata", base: &base }.search("a@esempio.it").await;
    assert_eq!(bad, Err(HibpError::BadKey));
    assert!(one_click(&net, &format!("{base}/esci/1")).await);
    assert!(!one_click(&net, &format!("{base}/altro")).await);
}

const HEADERS: &str = "Authentication-Results: mx.esempio.it;\r\n dkim=pass header.i=@negozio.example\r\n\
From: =?utf-8?q?Il_Negozio?= <news@mail.negozio.example>\r\nDate: Tue, 1 Dec 2026 10:00:00 +0100\r\n\
Subject: Benvenuto nel negozio\r\nList-Unsubscribe: <mailto:esci@negozio.example>,\r\n <https://negozio.example/esci?t=1>\r\n\
List-Unsubscribe-Post: List-Unsubscribe=One-Click\r\n\r\n";

#[test]
fn one_click_requires_a_valid_signature() {
    let ok = unsubscribe_links(HEADERS).unwrap();
    assert_eq!(ok.one_click.as_deref(), Some("https://negozio.example/esci?t=1"));
    assert_eq!(ok.mailto.as_deref(), Some("mailto:esci@negozio.example"));
    assert_eq!(unsubscribe_links(&HEADERS.replace("dkim=pass", "dkim=fail")).unwrap().one_click, None);
    let local = HEADERS.replace("https://negozio.example", "https://192.168.1.1");
    assert_eq!(unsubscribe_links(&local).unwrap().page, None);
}

#[tokio::test]
async fn mailbox_is_read_only_and_headers_only() {
    let (client, server) = tokio::io::duplex(64 * 1024);
    let log = tokio::spawn(async move {
        let mut io = BufReader::new(server);
        io.write_all(b"* OK pronto\r\n").await.unwrap();
        let mut seen = Vec::new();
        loop {
            let mut line = String::new();
            if io.read_line(&mut line).await.unwrap_or(0) == 0 {
                return seen;
            }
            let (tag, rest) = line.trim_end().split_once(' ').unwrap();
            let reply = match rest.split(' ').next().unwrap() {
                "LOGIN" if !rest.contains("giusta") => format!("{tag} NO no\r\n"),
                "LIST" => format!(
                    "* LIST (\\HasNoChildren \\All) \"/\" \"[Gmail]/Tutti i messaggi\"\r\n{tag} OK\r\n"
                ),
                "EXAMINE" => format!("* 1 EXISTS\r\n{tag} OK [READ-ONLY]\r\n"),
                "FETCH" => format!(
                    "* 1 FETCH (BODY[HEADER.FIELDS (FROM)] {{{}}}\r\n{HEADERS})\r\n{tag} OK\r\n",
                    HEADERS.len()
                ),
                _ => format!("{tag} OK\r\n"),
            };
            seen.push(rest.to_string());
            io.write_all(reply.as_bytes()).await.unwrap();
        }
    });
    let mut imap = Imap::start(client).await.unwrap();
    assert_eq!(imap.login("a@esempio.it", "sbagliata").await, Err(MailError::Login));
    assert_eq!(imap.login("a@esempio.it", "x\r\nDELETE INBOX").await, Err(MailError::Login));
    imap.login("a@esempio.it", "giusta").await.unwrap();
    let mut c = Collector::default();
    imap.headers(|b| c.add(b), |_| {}).await.unwrap();
    imap.logout().await;
    drop(imap);
    let senders = c.finish();
    assert_eq!((senders[0].name.as_str(), senders[0].host.as_str()), ("Il Negozio", "mail.negozio.example"));
    assert!(senders[0].signup && senders[0].unsubscribe.is_some());
    let seen = log.await.unwrap();
    assert!(seen.iter().any(|c| c == "EXAMINE \"[Gmail]/Tutti i messaggi\""), "{seen:?}");
    assert!(seen.iter().all(|c| !c.contains("SELECT") && !c.contains("DELETE") && !c.contains("STORE")));
    assert!(seen.iter().filter(|c| c.starts_with("FETCH")).all(|c| c.contains("BODY.PEEK[HEADER.FIELDS")));
}

struct Bench {
    handle: Handle,
    dir: PathBuf,
    vault: Arc<MemoryVault>,
    snapshot: Arc<Snapshot>,
    progress: Progress,
    notices: Vec<Notice>,
    planned: Vec<(Plan, bool)>,
    /// Per ogni tentativo, le caselle riuscite e quelle no.
    sent: Vec<(Vec<String>, Vec<String>)>,
}

fn boot(name: &str, sites: Vec<Site>, vault: Arc<MemoryVault>, verified: bool) -> Bench {
    let dir = std::env::temp_dir().join(format!("prospicio-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    if verified {
        // La verifica vera passa da IMAP: qui si scrive direttamente nell'archivio.
        let key = prospicio_core::store::new_key();
        vault.set("archive-key", &key).unwrap();
        let store = Store::open(&dir.join("prospicio.db"), &key).unwrap();
        store.set_verified("prova@esempio.it", 1).unwrap();
    }
    let handle = start(Config {
        dir: dir.clone(),
        vault: vault.clone(),
        net: Net::loopback().unwrap(),
        user_sites: sites,
        email_sites: vec![],
        google: None,
        wake: Arc::new(|| {}),
    });
    Bench {
        handle,
        dir,
        vault,
        snapshot: Arc::default(),
        progress: Progress::default(),
        notices: vec![],
        planned: vec![],
        sent: vec![],
    }
}

impl Bench {
    fn until(&mut self, what: &str, done: impl Fn(&Bench) -> bool) {
        let limit = Instant::now() + Duration::from_secs(20);
        while !done(self) {
            assert!(Instant::now() < limit, "attesa scaduta: {what} {:?}", self.notices);
            match self.handle.events.recv_timeout(Duration::from_millis(200)) {
                Ok(Event::Snapshot(s)) => self.snapshot = s,
                Ok(Event::Progress(p)) => self.progress = p,
                Ok(Event::Notice(n)) => self.notices.push(n),
                Ok(Event::Planned { plan, sending, .. }) => self.planned.push((plan, sending)),
                Ok(Event::MailSent { sent, failed, .. }) => self.sent.push((sent, failed)),
                _ => {}
            }
        }
    }

    fn add(&mut self, kind: Kind, value: &str) {
        let n = self.snapshot.identities.len();
        self.handle.send(Command::AddIdentities(vec![(kind, value.into())]));
        self.until("dato aggiunto", |b| b.snapshot.identities.len() > n);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn search_is_refused_without_a_verified_email() {
    let (base, hits) = server().await;
    let mut b = boot("vincolo", vec![site(&base, "sito")], Arc::default(), false);
    b.add(Kind::Username, "vero");
    b.handle.send(Command::StartScan);
    b.until("rifiuto", |b| b.notices.contains(&Notice::NeedVerification));
    b.handle
        .send(Command::Rebuild { emails: vec!["maria@esempio.it".into()], usernames: vec!["vero".into()] });
    b.until("scheda rifiutata", |b| b.notices.len() == 2 && b.notices[1] == Notice::NeedVerification);
    assert_eq!(hits.load(Ordering::SeqCst), 0, "nessuna richiesta deve partire");
    let dir = b.dir.clone();
    drop(b);
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn whole_journey_from_search_to_verified_removal() {
    let (base, _) = server().await;
    let mut hidden = site(&base, "sito");
    hidden.name = "delicato".into();
    hidden.sensitive = true;
    let sites = vec![site(&base, "sito"), site(&base, "sempre"), site(&base, "blocco"), hidden];
    let mut b = boot("viaggio", sites, Arc::default(), true);
    b.add(Kind::Username, "vero");
    b.add(Kind::Username, "inventato");
    b.handle.send(Command::StartScan);
    b.until("fine ricerca", |b| b.snapshot.summary.is_some_and(|s| s.complete));
    let summary = b.snapshot.summary.unwrap();
    assert_eq!((summary.checked, summary.silent), (3, 2));
    assert_eq!(b.snapshot.sites.len(), 1, "il sito che risponde sempre sì viene scartato");
    let row = b.snapshot.sites[0].clone();
    assert_eq!(row.primary, Primary::AskOwner);
    assert_eq!(row.reasons[0].url.as_deref(), Some("https://sito.example.com/vero"));

    b.handle.send(Command::SetOwnership(vec![row.key.clone()], Ownership::Mine));
    b.handle.send(Command::OpenCase { site_key: row.key.clone(), kind: CaseKind::Delete });
    b.until("pratica aperta", |b| b.snapshot.cases.len() == 1);
    let id = b.snapshot.cases[0].case.id;
    // L'interfaccia non può dichiarare da sola l'esito di un controllo.
    b.handle.send(Command::CaseAction(id, Action::SaysDone));
    b.handle.send(Command::CaseAction(id, Action::CheckGone));
    b.until("da verificare", |b| b.snapshot.cases[0].case.state == State::ToVerify);
    b.handle.send(Command::Recheck(id));
    b.until("ancora presente", |b| b.snapshot.cases[0].case.state == State::StillPresent);
    b.handle.send(Command::CaseAction(id, Action::SaysDone));
    b.handle.send(Command::CaseAction(id, Action::ConfirmDone));
    b.until("conclusa", |b| b.snapshot.cases[0].case.state == State::Done);
    assert_eq!(b.snapshot.cases[0].case.closed_by, Some(ClosedBy::User));
    b.until("segnata", |b| b.snapshot.sites[0].deleted);

    b.handle.send(Command::WipeAll);
    b.until("tutto eliminato", |b| b.snapshot.identities.is_empty() && b.snapshot.cases.is_empty());
    let dir = b.dir.clone();
    drop(b);
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn stopping_keeps_results_and_offers_to_resume() {
    let (base, _) = server().await;
    let sites = vec![site(&base, "sito"), site(&base, "lento")];
    let mut b = boot("ripresa", sites.clone(), Arc::default(), true);
    b.add(Kind::Username, "vero");
    b.handle.send(Command::StartScan);
    b.until("primo risultato", |b| b.progress.found == 1);
    b.handle.send(Command::StopScan);
    b.until("ricerca ferma", |b| b.snapshot.resumable && !b.progress.running);
    assert_eq!(b.snapshot.sites.len(), 1);

    let (dir, vault) = (b.dir.clone(), b.vault.clone());
    drop(b);
    let mut b = boot("ripresa", sites, vault, false);
    b.until("offerta di ripresa", |b| b.snapshot.resumable && b.snapshot.sites.len() == 1);
    b.handle.send(Command::ResumeScan);
    b.until("ripresa", |b| b.progress.running);
    assert_eq!(b.progress.total, 1, "riparte solo da ciò che manca");
    drop(b);
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn passwords_never_reach_the_archive() {
    let mut b = boot("password", vec![], Arc::default(), true);
    b.until("avvio", |b| b.snapshot.verified);
    let csv = b.dir.join("export.csv");
    let text = format!(
        "name,url,username,password,note\nA,https://www.esempio.it/,prova@esempio.it,{PASSWORD},\nB,https://b.it,altro@b.it,{PASSWORD},\n"
    );
    std::fs::write(&csv, text).unwrap();
    b.handle.send(Command::ImportCsv(csv.clone()));
    b.until("importazione", |b| b.snapshot.sites.len() == 1);
    assert!(!format!("{:?}{:?}", b.snapshot, b.notices).contains(PASSWORD));
    b.handle.send(Command::DeleteImportedCsv);
    b.until("file eliminato", |b| b.notices.contains(&Notice::CsvDeleted(true)));
    assert!(!csv.exists());
    let dir = b.dir.clone();
    drop(b);
    for f in std::fs::read_dir(&dir).unwrap().flatten() {
        let data = std::fs::read(f.path()).unwrap();
        for secret in [PASSWORD, "prova@esempio.it", "altro@b.it"] {
            assert!(memchr::memmem::find(&data, secret.as_bytes()).is_none(), "{secret} in {:?}", f.path());
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn bundled_data_is_valid() {
    use prospicio_core::domain::safe_https;
    use prospicio_core::removal::catalog::Catalog;
    let sites = prospicio_core::sources::username::load();
    assert!(sites.len() > 600);
    for s in &sites {
        for u in [&s.check_url, &s.page_url] {
            assert!(safe_https(&u.replace("{account}", "prova")).is_some(), "{}: {u}", s.name);
        }
        let clear = !s.found_text.is_empty() || s.found_code != s.absent_code;
        assert!(clear && !s.name.is_empty(), "{}", s.name);
    }
    let catalog = Catalog::load();
    assert!(catalog.entries().len() > 2500);
    for e in catalog.entries() {
        assert!(safe_https(&e.url).is_some() && !e.domains.is_empty() && !e.name.is_empty(), "{}", e.name);
        assert!(e.email.as_ref().is_none_or(|m| m.contains('@')));
    }
    assert_eq!(catalog.site_key("www.amazon.it"), catalog.site_key("amazon.com"));
}

#[tokio::test(flavor = "multi_thread")]
async fn finds_who_to_write_to_and_notices_a_broken_site() {
    let (base, _) = server().await;
    let net = Net::loopback().unwrap();
    let p = plan(&net, "esempio.it", &format!("{base}/casa"), &format!("{base}/rotto"), None).await;
    assert_eq!(p.health, Health::Broken(1014));
    let c = p.contact.unwrap();
    assert_eq!((c.email.as_str(), c.sure), ("privacy@esempio.it", true));
    assert_eq!(p.policy, Some(format!("{base}/informativa")));

    let p = plan(&net, "altro.it", &format!("{base}/sito/x"), &format!("{base}/casa"), None).await;
    assert_eq!((p.contact, p.health), (None, Health::Works));

    let (base, hits) = server().await;
    let p = plan(&net, "mail.vresp.com", &base, &base, None).await;
    assert!(p.relay && hits.load(Ordering::SeqCst) == 0);
}

/// Un sito del catalogo che ha già un indirizzo a cui scrivere.
fn site_with_address() -> String {
    let catalog = prospicio_core::removal::catalog::Catalog::load();
    catalog.entries().iter().find(|e| e.email.is_some()).unwrap().domains[0].clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn sends_alone_only_after_consent_and_never_claims_a_failed_send() {
    let mut b = boot("da-solo", vec![], Arc::default(), true);
    let key = site_with_address();
    // La porta 1 rifiuta la connessione: l'invio parte ma non può riuscire.
    let mailbox =
        r#"[{"email":"prova@esempio.it","hosts":{"imap":"127.0.0.1","smtp":"127.0.0.1","smtp_port":1}}]"#;
    let archive = b.vault.get("archive-key").unwrap().unwrap();
    Store::open(&b.dir.join("prospicio.db"), &archive).unwrap().set_setting("mailboxes", mailbox).unwrap();
    b.vault.set("mailbox:prova@esempio.it", b"finta").unwrap();

    b.handle.send(Command::Delete(key.clone()));
    b.until("piano", |b| b.planned.len() == 1);
    assert!(b.planned[0].0.contact.as_ref().is_some_and(|c| c.sure));
    assert!(!b.planned[0].1, "senza consenso non parte nulla");

    b.handle.send(Command::SetAutoSend(true));
    b.handle.send(Command::Delete(key.clone()));
    b.handle.send(Command::CancelDelete(key.clone()));
    b.until("annullato", |b| b.planned.len() == 2);
    assert!(!b.planned[1].1, "annullare ferma l'invio");

    b.handle.send(Command::Delete(key.clone()));
    b.handle.send(Command::Delete(key));
    b.until("tentativo", |b| b.sent.len() == 1);
    assert_eq!(b.sent, [(vec![], vec!["prova@esempio.it".to_string()])]);
    assert_eq!(b.planned.len(), 3, "due clic, un solo tentativo");
    assert_eq!(b.snapshot.cases.len(), 1);
    assert_eq!(b.snapshot.cases[0].case.state, State::Todo);
    let dir = b.dir.clone();
    drop(b);
    std::fs::remove_dir_all(dir).unwrap();
}
