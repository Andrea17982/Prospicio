//! Motore: un thread dedicato con rete asincrona e un solo scrittore dell'archivio.
//! L'interfaccia invia [`Command`] e riceve [`Event`] con istantanee già pronte.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::task::{AbortHandle, JoinHandle};
use tokio::time::Instant;
use zeroize::Zeroizing;

use crate::dates::{civil, now};
use crate::domain::host_of;
use crate::identity::{Identity, Kind};
use crate::net::Net;
use crate::ownership::{self, Google};
use crate::removal::cases::{Action, Case, CaseData, CaseKind, ClosedBy, Group, State};
use crate::removal::catalog::{Catalog, Difficulty, Entry};
use crate::removal::contact::{self, Contact, Plan, is_relay};
use crate::removal::send;
use crate::removal::templates::{Draft, Facts, draft};
use crate::scan::{HostGate, Outcome, run_all};
use crate::sources::breaches::{Breach, Hibp, HibpError};
use crate::sources::dossier::{self, Dossier};
use crate::sources::email::EmailSite;
use crate::sources::mailbox::{self, Collector, Hosts, MailError, Provider, Sender as MailSender};
use crate::sources::passwords::{self, CsvError};
use crate::sources::username::Site;
use crate::sources::{Enabled, Source};
use crate::store::{Finding, Newsletter, Ownership, Store, new_key};
use crate::vault::Vault;

const KEY_NAME: &str = "archive-key";
const HIBP_NAME: &str = "hibp-key";
/// Al massimo venti aggiornamenti al secondo verso l'interfaccia.
const FLUSH: Duration = Duration::from_millis(50);
const HOUSEKEEPING: Duration = Duration::from_secs(600);

pub type Secret = Zeroizing<String>;

pub enum Command {
    AddIdentities(Vec<(Kind, String)>),
    RemoveIdentity(i64),
    /// `hosts` serve solo per i domini che Prospicio non conosce.
    VerifyMailbox {
        email: String,
        password: Secret,
        hosts: Option<Hosts>,
        remember: bool,
    },
    VerifyGoogle,
    ForgetMailbox(String),
    SetEnabled(Enabled),
    SetEnglish(bool),
    SetHibpKey(Option<Secret>),
    StartScan,
    ResumeScan,
    StopScan,
    ImportCsv(PathBuf),
    DeleteImportedCsv,
    SetOwnership(Vec<String>, Ownership),
    OpenCase {
        site_key: String,
        kind: CaseKind,
    },
    OpenCases(Vec<String>),
    /// Prova a fare tutto da solo: cerca a chi scrivere e, se la persona lo ha scelto, invia.
    Delete(String),
    CancelDelete(String),
    /// Ricostruisce la scheda. Delle email indicate contano solo quelle verificate.
    Rebuild {
        emails: Vec<String>,
        usernames: Vec<String>,
    },
    /// Gruppi di dati chiusi o nascosti nella pagina Cerca.
    SetGroups(Groups),
    /// Dopo la prima richiesta vista per intero, le successive partono senza chiedere.
    SetAutoSend(bool),
    CaseAction(i64, Action),
    DeleteCase(i64),
    PrepareDraft {
        case: i64,
        english: bool,
    },
    /// La persona dichiara di aver inviato la richiesta con il proprio programma di posta.
    DeclareSent {
        case: i64,
        address: String,
    },
    /// Invio dalla casella collegata, dopo che la persona ha visto il testo completo.
    SendDraft {
        case: i64,
        draft: Draft,
        english: bool,
    },
    Recheck(i64),
    Unsubscribe(Vec<String>),
    Export(PathBuf),
    WipeAll,
}

pub enum Event {
    Snapshot(Arc<Snapshot>),
    Progress(Progress),
    Verified(Result<String, MailError>),
    CsvImported {
        sites: usize,
        others: usize,
    },
    CaseOpened(i64),
    DraftReady {
        case: i64,
        draft: Draft,
        english: bool,
        /// Caselle da cui parte: per una cancellazione, tutte quelle collegate al sito.
        from: Vec<String>,
        /// Email collegate al sito da cui non può partire, perché manca la casella.
        missing: Vec<String>,
    },
    /// Esito della ricerca di un contatto. `sending`: la richiesta sta già partendo da sola.
    Planned {
        site_key: String,
        case: i64,
        plan: Plan,
        sending: bool,
    },
    MailSent {
        case: i64,
        to: String,
        /// Caselle da cui il server ha accettato il messaggio, e caselle da cui non è partito.
        sent: Vec<String>,
        failed: Vec<String>,
    },
    Dossier(Arc<Dossier>),
    OpenUrl(String),
    Notice(Notice),
    Wiped,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    NeedVerification,
    NothingToSearch,
    Duplicates(usize),
    BadHibpKey,
    HibpUnavailable,
    MailboxFailed(MailError),
    CannotCheckNow,
    Unsubscribed { done: usize, failed: usize },
    Csv(CsvError),
    CsvDeleted(bool),
    Exported(bool),
    Storage(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Progress {
    pub running: bool,
    pub done: usize,
    pub total: usize,
    pub found: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    pub checked: usize,
    pub silent: usize,
    pub at: i64,
    pub complete: bool,
}

/// Ogni gruppo è indicato dal suo primo tipo di dato.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Groups {
    pub closed: Vec<Kind>,
    pub hidden: Vec<Kind>,
}

#[derive(Clone, Debug)]
pub struct Reason {
    pub source: Source,
    pub identity: Option<String>,
    pub url: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Certainty {
    ToCheck,
    Likely,
    Certain,
}

/// L'unico pulsante principale di una riga.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Primary {
    AskOwner,
    Delete,
    Request,
    HowTo,
    Follow(i64),
    Nothing,
}

#[derive(Clone, Debug)]
pub struct SiteRow {
    pub key: String,
    pub name: String,
    pub reasons: Vec<Reason>,
    pub certainty: Certainty,
    pub ownership: Ownership,
    pub sensitive: bool,
    pub entry: Option<Arc<Entry>>,
    pub deleted: bool,
    pub primary: Primary,
}

#[derive(Clone, Debug)]
pub struct CaseRow {
    pub case: Case,
    pub name: String,
    pub entry: Option<Arc<Entry>>,
    pub recheckable: bool,
    /// Caselle collegate al sito da cui la richiesta già inviata non è ancora partita.
    pub unsent: Vec<String>,
    pub events: Vec<(i64, State)>,
}

#[derive(Clone, Debug)]
pub struct BreachRow {
    pub breach: Breach,
    pub emails: Vec<String>,
    pub site_key: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    OneClick,
    Mail,
    Page,
    None,
}

#[derive(Clone, Debug)]
pub struct NewsletterRow {
    pub item: Newsletter,
    pub way: Way,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub identities: Vec<Identity>,
    pub groups: Groups,
    pub verified: bool,
    pub enabled: Enabled,
    pub english: bool,
    pub mailboxes: Vec<String>,
    pub hibp_key: bool,
    pub google: bool,
    pub auto_send: bool,
    pub sites: Vec<SiteRow>,
    pub breaches: Vec<BreachRow>,
    pub newsletters: Vec<NewsletterRow>,
    pub cases: Vec<CaseRow>,
    pub summary: Option<Summary>,
    pub resumable: bool,
}

#[derive(Clone, Serialize, Deserialize)]
struct Mailbox {
    email: String,
    hosts: Hosts,
}

enum Internal {
    Checked { identity: i64, source: Source, item: String, outcome: Outcome, finding: Option<Finding> },
    Breaches { identity: i64, result: Result<Vec<Breach>, HibpError> },
    Mail { identity: i64, result: Result<Vec<MailSender>, MailError> },
    ScanDone,
    Verified { result: Result<String, MailError>, remember: Option<(Hosts, Secret)> },
    Sent { case: i64, to: String, english: bool, sent: Vec<String>, failed: Vec<String> },
    Planned { case: i64, site_key: String, plan: Plan },
    Rebuilt(Dossier),
    Rechecked { case: i64, outcome: Outcome },
    Unsubscribed { host: String, ok: bool },
    UnsubscribeDone { done: usize, failed: usize },
}

pub struct Config {
    /// Cartella dell'archivio.
    pub dir: PathBuf,
    pub vault: Arc<dyn Vault>,
    pub net: Net,
    pub user_sites: Vec<Site>,
    pub email_sites: Vec<EmailSite>,
    pub google: Option<Google>,
    pub wake: Arc<dyn Fn() + Send + Sync>,
}

pub struct Handle {
    commands: Option<UnboundedSender<Command>>,
    pub events: Receiver<Event>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Handle {
    pub fn send(&self, command: Command) {
        if let Some(tx) = &self.commands {
            let _ = tx.send(command);
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.commands = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

pub fn start(config: Config) -> Handle {
    let (tx, rx) = unbounded_channel();
    let (event_tx, events) = channel();
    let thread = std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build();
        let wake = config.wake.clone();
        let fail = |e: String| {
            let _ = event_tx.send(Event::Notice(Notice::Storage(e)));
            wake();
        };
        match runtime {
            Ok(rt) => {
                match Engine::new(config, event_tx.clone()) {
                    Ok(engine) => rt.block_on(engine.run(rx)),
                    Err(e) => fail(e),
                }
                rt.shutdown_timeout(Duration::from_millis(200));
            }
            Err(e) => fail(e.to_string()),
        }
    });
    Handle { commands: Some(tx), events, thread: Some(thread) }
}

struct Engine {
    config: Config,
    store: Store,
    catalog: Catalog,
    entries: HashMap<String, Arc<Entry>>,
    user_sites: Arc<Vec<Site>>,
    email_sites: Arc<Vec<EmailSite>>,
    gate: HostGate,
    events: Sender<Event>,
    internal: UnboundedSender<Internal>,
    inbox: Option<UnboundedReceiver<Internal>>,
    scan: Option<AbortHandle>,
    progress: Progress,
    /// Riapertura dopo una chiusura a metà ricerca.
    resumable: bool,
    csv: Option<PathBuf>,
    /// Risultati della ricerca dei contatti, tenuti finché l'app è aperta.
    plans: HashMap<String, Plan>,
    /// Siti per cui la persona ha premuto Elimina e non ha annullato.
    deleting: HashSet<String>,
    dirty: bool,
}

fn db_path(dir: &Path) -> PathBuf {
    dir.join("prospicio.db")
}

fn open_store(dir: &Path, vault: &dyn Vault) -> Result<Store, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let key = match vault.get(KEY_NAME)? {
        Some(k) => Zeroizing::new(k),
        None => {
            let k = new_key();
            vault.set(KEY_NAME, &k)?;
            k
        }
    };
    Store::open(&db_path(dir), &key)
}

fn mailbox_secret(email: &str) -> String {
    format!("mailbox:{email}")
}

#[cfg(windows)]
fn system_english() -> bool {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    // SAFETY: nessun parametro o puntatore. Il LANGID usa 10 bit per la lingua primaria.
    let id = unsafe { GetUserDefaultUILanguage() };
    id != 0 && id & 0x03ff != 0x10
}

#[cfg(not(windows))]
fn system_english() -> bool {
    false
}

impl Engine {
    fn new(mut config: Config, events: Sender<Event>) -> Result<Engine, String> {
        let store = open_store(&config.dir, config.vault.as_ref())?;
        let (internal, inbox) = unbounded_channel();
        let user_sites = Arc::new(std::mem::take(&mut config.user_sites));
        let email_sites = Arc::new(std::mem::take(&mut config.email_sites));
        let resumable = store.setting("scan-open").is_some();
        Ok(Engine {
            config,
            store,
            catalog: Catalog::load(),
            entries: HashMap::new(),
            user_sites,
            email_sites,
            gate: HostGate::default(),
            events,
            internal,
            inbox: Some(inbox),
            scan: None,
            progress: Progress::default(),
            resumable,
            csv: None,
            plans: HashMap::new(),
            deleting: HashSet::new(),
            dirty: true,
        })
    }

    async fn run(mut self, mut commands: UnboundedReceiver<Command>) {
        let mut inbox = self.inbox.take().expect("motore avviato una volta");
        let mut housekeeping = tokio::time::interval(HOUSEKEEPING);
        let mut last_flush = Instant::now() - FLUSH;
        loop {
            tokio::select! {
                command = commands.recv() => match command {
                    Some(c) => self.guard(|e| e.command(c)),
                    None => break,
                },
                Some(first) = inbox.recv() => {
                    // I risultati arrivati insieme finiscono in una sola transazione.
                    let mut batch = vec![first];
                    while batch.len() < 256 && let Ok(more) = inbox.try_recv() {
                        batch.push(more);
                    }
                    self.guard(|e| e.internal(batch));
                }
                _ = housekeeping.tick() => self.guard(Engine::tick_cases),
                () = tokio::time::sleep_until(last_flush + FLUSH), if self.dirty => {
                    last_flush = Instant::now();
                    self.dirty = false;
                    self.guard(Engine::publish);
                }
            }
        }
        if let Some(scan) = self.scan.take() {
            scan.abort();
        }
    }

    fn guard(&mut self, work: impl FnOnce(&mut Engine) -> rusqlite::Result<()>) {
        if let Err(e) = work(self) {
            self.notice(Notice::Storage(e.to_string()));
        }
    }

    fn emit(&self, event: Event) {
        let _ = self.events.send(event);
        (self.config.wake)();
    }

    fn notice(&self, notice: Notice) {
        self.emit(Event::Notice(notice));
    }

    fn entry(&mut self, site_key: &str) -> Option<Arc<Entry>> {
        if let Some(e) = self.entries.get(site_key) {
            return Some(e.clone());
        }
        let e = Arc::new(self.catalog.lookup(site_key)?.clone());
        self.entries.insert(site_key.to_string(), e.clone());
        Some(e)
    }

    fn mailboxes(&self) -> Vec<Mailbox> {
        self.store.setting("mailboxes").and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    fn save_mailboxes(&self, list: &[Mailbox]) -> rusqlite::Result<()> {
        self.store.set_setting("mailboxes", &serde_json::to_string(list).expect("testo serializzabile"))
    }

    fn password(&self, email: &str) -> Option<Secret> {
        let raw = Zeroizing::new(self.config.vault.get(&mailbox_secret(email)).ok()??);
        std::str::from_utf8(&raw).ok().map(|s| Zeroizing::new(s.to_string()))
    }

    fn enabled(&self) -> Enabled {
        self.store.setting("enabled").and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    fn command(&mut self, command: Command) -> rusqlite::Result<()> {
        self.dirty = true;
        match command {
            Command::AddIdentities(items) => {
                let duplicates = self.store.add_identities(&items)?;
                if duplicates > 0 {
                    self.notice(Notice::Duplicates(duplicates));
                }
            }
            Command::RemoveIdentity(id) => self.store.remove_identity(id)?,
            Command::VerifyMailbox { email, password, hosts, remember } => {
                self.verify_mailbox(email, password, hosts, remember);
            }
            Command::VerifyGoogle => self.verify_google(),
            Command::ForgetMailbox(email) => {
                let _ = self.config.vault.delete(&mailbox_secret(&email));
                let mut list = self.mailboxes();
                list.retain(|m| m.email != email);
                self.save_mailboxes(&list)?;
            }
            Command::SetEnabled(e) => {
                self.store
                    .set_setting("enabled", &serde_json::to_string(&e).expect("testo serializzabile"))?;
            }
            Command::SetEnglish(on) => self.store.set_setting("english", if on { "1" } else { "0" })?,
            Command::SetHibpKey(key) => {
                let result = match key {
                    Some(k) => self.config.vault.set(HIBP_NAME, k.trim().as_bytes()),
                    None => self.config.vault.delete(HIBP_NAME),
                };
                if let Err(e) = result {
                    self.notice(Notice::Storage(e));
                }
            }
            Command::StartScan => {
                self.store.clear_progress()?;
                self.start_scan()?;
            }
            Command::ResumeScan => self.start_scan()?,
            Command::StopScan => {
                if let Some(scan) = self.scan.take() {
                    scan.abort();
                    self.finish_scan(false)?;
                }
            }
            Command::ImportCsv(path) => self.import_csv(path)?,
            Command::DeleteImportedCsv => {
                if let Some(path) = self.csv.take() {
                    self.notice(Notice::CsvDeleted(std::fs::remove_file(path).is_ok()));
                }
            }
            Command::SetOwnership(keys, value) => {
                self.store.batch(|s| keys.iter().try_for_each(|k| s.set_ownership(k, value)))?;
            }
            Command::OpenCase { site_key, kind } => {
                let id = self.open_case(site_key, kind)?;
                self.publish()?;
                self.emit(Event::CaseOpened(id));
            }
            Command::OpenCases(keys) => {
                for key in keys {
                    self.open_case(key, CaseKind::Delete)?;
                }
            }
            Command::Delete(site_key) => {
                let id = self.open_case(site_key.clone(), CaseKind::Delete)?;
                self.publish()?;
                // Un secondo clic non deve far partire due richieste.
                if self.deleting.insert(site_key.clone()) {
                    self.look_for_contact(id, site_key)?;
                }
            }
            Command::Rebuild { emails, usernames } => self.rebuild(&emails, usernames)?,
            Command::CancelDelete(site_key) => {
                self.deleting.remove(&site_key);
            }
            Command::SetAutoSend(on) => {
                self.store.set_setting("auto-send", if on { "1" } else { "0" })?;
            }
            Command::SetGroups(g) => {
                self.store
                    .set_setting("groups", &serde_json::to_string(&g).expect("testo serializzabile"))?;
            }
            Command::CaseAction(id, action) => {
                // Gli esiti di un controllo li decide solo il motore.
                if !matches!(action, Action::CheckGone | Action::CheckPresent) {
                    self.act(id, action, |_| {})?;
                }
            }
            Command::DeleteCase(id) => self.store.delete_case(id)?,
            Command::PrepareDraft { case, english } => self.prepare(case, english)?,
            Command::DeclareSent { case, address } => {
                // Se era già partita da alcune caselle, la persona ha completato le altre.
                let rest = match self.case(case)? {
                    Some(c) if c.is_waiting() => self.senders(&c)?.0.into_iter().map(|m| m.email).collect(),
                    _ => Vec::new(),
                };
                self.mark_sent(case, address, None, rest)?;
            }
            Command::SendDraft { case, draft, english } => self.send_draft(case, draft, english)?,
            Command::Recheck(id) => self.recheck(id)?,
            Command::Unsubscribe(hosts) => self.unsubscribe(&hosts)?,
            Command::Export(path) => {
                let text = self.export()?;
                self.notice(Notice::Exported(std::fs::write(path, text).is_ok()));
            }
            Command::WipeAll => self.wipe(),
        }
        Ok(())
    }

    fn internal(&mut self, batch: Vec<Internal>) -> rusqlite::Result<()> {
        self.dirty = true;
        let mut progressed = false;
        let mut later = Vec::new();
        self.store.batch(|store| {
            for message in batch {
                if let Internal::Checked { identity, source, item, outcome, finding } = message {
                    // L'identità può essere stata tolta durante la ricerca: la riga non serve più.
                    let answered = !matches!(outcome, Outcome::Unverifiable(_));
                    if store.mark_checked(identity, source, &item, answered).is_ok()
                        && let Some(f) = finding
                    {
                        store.add_finding(&f)?;
                        self.progress.found += 1;
                    }
                    self.progress.done += 1;
                    progressed = true;
                } else {
                    later.push(message);
                }
            }
            Ok(())
        })?;
        if progressed {
            self.emit(Event::Progress(self.progress));
        }
        for message in later {
            self.internal_one(message)?;
        }
        Ok(())
    }

    fn internal_one(&mut self, message: Internal) -> rusqlite::Result<()> {
        match message {
            Internal::Checked { .. } => {}
            Internal::Breaches { identity, result } => {
                self.step();
                match result {
                    Ok(list) => self.save_breaches(identity, &list)?,
                    Err(HibpError::BadKey) => self.notice(Notice::BadHibpKey),
                    Err(HibpError::Unavailable) => self.notice(Notice::HibpUnavailable),
                }
            }
            Internal::Mail { identity, result } => {
                self.step();
                match result {
                    Ok(list) => self.save_senders(identity, &list)?,
                    Err(e) => self.notice(Notice::MailboxFailed(e)),
                }
            }
            Internal::ScanDone => {
                if self.scan.take().is_some() {
                    self.finish_scan(true)?;
                }
            }
            Internal::Verified { result, remember } => {
                if let Ok(email) = &result {
                    self.store.set_verified(email, now())?;
                    if let Some((hosts, password)) = remember {
                        match self.config.vault.set(&mailbox_secret(email), password.as_bytes()) {
                            Ok(()) => {
                                let mut list = self.mailboxes();
                                list.retain(|m| m.email != *email);
                                list.push(Mailbox { email: email.clone(), hosts });
                                self.save_mailboxes(&list)?;
                            }
                            Err(e) => self.notice(Notice::Storage(e)),
                        }
                    }
                }
                self.publish()?;
                self.emit(Event::Verified(result));
            }
            Internal::Sent { case, to, english, sent, failed } => {
                if !sent.is_empty() {
                    self.mark_sent(case, to.clone(), Some(english), sent.clone())?;
                }
                self.publish()?;
                self.emit(Event::MailSent { case, to, sent, failed });
            }
            Internal::Planned { case, site_key, plan } => {
                self.plans.insert(site_key.clone(), plan.clone());
                let sending = self.deleting.remove(&site_key) && self.send_alone(case, &plan)?;
                self.emit(Event::Planned { site_key, case, plan, sending });
            }
            Internal::Rebuilt(d) => {
                // Un profilo confermato resta tale anche dopo aver tolto il codice.
                let mut proofs = self.proofs();
                for p in d.profiles.iter().filter(|p| p.proven) {
                    let key = dossier::proof_key(p.site, &p.username);
                    if !proofs.contains(&key) {
                        proofs.push(key);
                    }
                }
                self.store
                    .set_setting("proofs", &serde_json::to_string(&proofs).expect("testo serializzabile"))?;
                self.emit(Event::Dossier(Arc::new(d)));
            }
            Internal::Rechecked { case, outcome } => match outcome {
                Outcome::Found => self.act(case, Action::CheckPresent, |_| {})?,
                Outcome::NotFound => self.act(case, Action::CheckGone, |_| {})?,
                Outcome::Unverifiable(_) => self.notice(Notice::CannotCheckNow),
            },
            Internal::Unsubscribed { host, ok } => {
                if ok {
                    self.store.newsletter_left(&host, now())?;
                }
            }
            Internal::UnsubscribeDone { done, failed } => self.notice(Notice::Unsubscribed { done, failed }),
        }
        Ok(())
    }

    fn step(&mut self) {
        self.progress.done += 1;
        self.emit(Event::Progress(self.progress));
    }

    // --- Verifica dell'email ---

    fn verify_mailbox(&self, email: String, password: Secret, hosts: Option<Hosts>, remember: bool) {
        // Per i servizi noti il server non si può cambiare: altrimenti la verifica non proverebbe nulla.
        let hosts = match mailbox::provider(&email) {
            Provider::Known { hosts, .. } => Some(hosts),
            Provider::Unsupported => None,
            Provider::Unknown => hosts,
        };
        let tx = self.internal.clone();
        tokio::spawn(async move {
            let message = match hosts {
                None => Internal::Verified { result: Err(MailError::Protocol), remember: None },
                Some(hosts) => {
                    let result = ownership::by_imap(&hosts, &email, &password).await.map(|()| email);
                    Internal::Verified { result, remember: remember.then_some((hosts, password)) }
                }
            };
            let _ = tx.send(message);
        });
    }

    fn verify_google(&self) {
        let Some(app) = self.config.google.clone() else { return };
        let (net, tx) = (self.config.net.clone(), self.internal.clone());
        let (events, wake) = (self.events.clone(), self.config.wake.clone());
        tokio::spawn(async move {
            let open = |url| {
                let _ = events.send(Event::OpenUrl(url));
                wake();
            };
            let result = ownership::by_google(&net, &app, open).await;
            let _ = tx.send(Internal::Verified { result, remember: None });
        });
    }

    // --- Ricerca ---

    fn start_scan(&mut self) -> rusqlite::Result<()> {
        if self.scan.is_some() {
            return Ok(());
        }
        if !self.store.has_verified_email()? {
            self.notice(Notice::NeedVerification);
            return Ok(());
        }
        let enabled = self.enabled();
        let identities = self.store.identities()?;
        let of = |kind: Kind| -> Vec<(i64, String)> {
            identities.iter().filter(|i| i.kind == kind).map(|i| (i.id, i.value.clone())).collect()
        };
        let (usernames, emails) = (of(Kind::Username), of(Kind::Email));
        let already = self.store.checked()?;
        let missing = |list: &[(i64, String)], source: Source, item: &str| -> Vec<(i64, String)> {
            list.iter()
                .filter(|(id, _)| !already.contains(&(*id, source.key().to_string(), item.to_string())))
                .cloned()
                .collect()
        };
        let mut total = 0;
        let mut jobs: Vec<std::pin::Pin<Box<dyn Future<Output = ()> + Send>>> = Vec::new();

        if enabled.username {
            for (index, site) in self.user_sites.iter().enumerate() {
                let targets = missing(&usernames, Source::Username, &site.name);
                if site.protected || (site.sensitive && !enabled.sensitive) || targets.is_empty() {
                    continue;
                }
                total += targets.len();
                let site_key = self.catalog.site_key(&site.host);
                let (sites, net, gate, tx) = (
                    self.user_sites.clone(),
                    self.config.net.clone(),
                    self.gate.clone(),
                    self.internal.clone(),
                );
                jobs.push(Box::pin(async move {
                    let site = &sites[index];
                    let mut reliable = None;
                    for (identity, name) in targets {
                        let outcome = site.check(&net, &gate, &name, &mut reliable).await;
                        let finding = (outcome == Outcome::Found).then(|| Finding {
                            site_key: site_key.clone(),
                            source: Source::Username,
                            identity_id: Some(identity),
                            url: Some(site.page(&name)),
                            item: site.name.clone(),
                            ownership: Ownership::Unknown,
                            sensitive: site.sensitive,
                            first_seen: now(),
                        });
                        let item = site.name.clone();
                        let _ = tx.send(Internal::Checked {
                            identity,
                            source: Source::Username,
                            item,
                            outcome,
                            finding,
                        });
                    }
                }));
            }
        }
        if enabled.email {
            for (index, site) in self.email_sites.iter().enumerate() {
                let targets = missing(&emails, Source::Email, &site.name);
                if targets.is_empty() {
                    continue;
                }
                total += targets.len();
                let site_key = self.catalog.site_key(&site.domain);
                let (sites, net, gate, tx) = (
                    self.email_sites.clone(),
                    self.config.net.clone(),
                    self.gate.clone(),
                    self.internal.clone(),
                );
                jobs.push(Box::pin(async move {
                    let site = &sites[index];
                    for (identity, email) in targets {
                        let outcome = site.check(&net, &gate, &email).await;
                        let finding = (outcome == Outcome::Found).then(|| Finding {
                            site_key: site_key.clone(),
                            source: Source::Email,
                            identity_id: Some(identity),
                            url: None,
                            item: site.name.clone(),
                            ownership: Ownership::Mine,
                            sensitive: false,
                            first_seen: now(),
                        });
                        let item = site.name.clone();
                        let _ = tx.send(Internal::Checked {
                            identity,
                            source: Source::Email,
                            item,
                            outcome,
                            finding,
                        });
                    }
                }));
            }
        }
        if enabled.breaches
            && let Some(key) = self.hibp_key()
        {
            total += emails.len();
            let (net, tx, emails) = (self.config.net.clone(), self.internal.clone(), emails.clone());
            jobs.push(Box::pin(async move {
                for (identity, email) in emails {
                    let result = Hibp::new(&net, &key).search(&email).await;
                    let _ = tx.send(Internal::Breaches { identity, result });
                }
            }));
        }
        if enabled.mailbox {
            for m in self.mailboxes() {
                let Some(identity) = emails.iter().find(|(_, e)| *e == m.email).map(|(id, _)| *id) else {
                    continue;
                };
                let Some(password) = self.password(&m.email) else { continue };
                total += 1;
                let tx = self.internal.clone();
                jobs.push(Box::pin(async move {
                    let result = read_mailbox(&m, &password).await;
                    let _ = tx.send(Internal::Mail { identity, result });
                }));
            }
        }
        if jobs.is_empty() {
            self.notice(Notice::NothingToSearch);
            return Ok(());
        }
        self.store.set_setting("scan-open", "1")?;
        self.resumable = false;
        self.progress = Progress { running: true, done: 0, total, found: 0 };
        self.emit(Event::Progress(self.progress));
        let tx = self.internal.clone();
        let task: JoinHandle<()> = tokio::spawn(async move {
            run_all(jobs).await;
            let _ = tx.send(Internal::ScanDone);
        });
        self.scan = Some(task.abort_handle());
        Ok(())
    }

    fn finish_scan(&mut self, complete: bool) -> rusqlite::Result<()> {
        if complete {
            self.store.remove_setting("scan-open")?;
        }
        self.resumable = !complete;
        let mut items: HashMap<(String, String), bool> = HashMap::new();
        for (source, item, answered) in self.store.progress_rows()? {
            *items.entry((source, item)).or_insert(true) &= answered;
        }
        let silent = items.values().filter(|ok| !**ok).count();
        let summary = Summary { checked: items.len(), silent, at: now(), complete };
        self.store.set_setting("summary", &serde_json::to_string(&summary).expect("testo serializzabile"))?;
        self.progress.running = false;
        self.publish()?;
        self.emit(Event::Progress(self.progress));
        Ok(())
    }

    fn hibp_key(&self) -> Option<Secret> {
        let raw = Zeroizing::new(self.config.vault.get(HIBP_NAME).ok()??);
        std::str::from_utf8(&raw).ok().map(|s| Zeroizing::new(s.to_string()))
    }

    fn save_breaches(&mut self, identity: i64, list: &[Breach]) -> rusqlite::Result<()> {
        let at = now();
        for b in list {
            self.store.save_breach(identity, b)?;
            if let Some(host) = host_of(&b.domain) {
                self.store.add_finding(&Finding {
                    site_key: self.catalog.site_key(&host),
                    source: Source::Breach,
                    identity_id: Some(identity),
                    url: None,
                    item: b.name.clone(),
                    ownership: Ownership::Mine,
                    sensitive: b.sensitive,
                    first_seen: at,
                })?;
            }
        }
        Ok(())
    }

    fn save_senders(&mut self, identity: i64, list: &[MailSender]) -> rusqlite::Result<()> {
        let at = now();
        self.store.batch(|store| {
            for s in list {
                if (s.signup || s.receipt) && !is_relay(&s.host) {
                    store.add_finding(&Finding {
                        site_key: self.catalog.site_key(&s.host),
                        source: Source::Mailbox,
                        identity_id: Some(identity),
                        url: None,
                        item: String::new(),
                        ownership: Ownership::Mine,
                        sensitive: false,
                        first_seen: at,
                    })?;
                }
                if s.unsubscribe.is_some() || s.receipt {
                    store.save_newsletter(&Newsletter {
                        host: s.host.clone(),
                        name: s.name.clone(),
                        links: s.unsubscribe.clone(),
                        messages: s.messages,
                        last_seen: s.last_seen,
                        receipt: s.receipt,
                        left_at: None,
                    })?;
                }
            }
            Ok(())
        })
    }

    fn import_csv(&mut self, path: PathBuf) -> rusqlite::Result<()> {
        let identities = self.store.identities()?;
        let mine: HashMap<String, i64> = identities
            .iter()
            .filter(|i| matches!(i.kind, Kind::Email | Kind::Username))
            .map(|i| (i.value.to_lowercase(), i.id))
            .collect();
        let import = match passwords::import(&path, |u| mine.contains_key(u)) {
            Ok(i) => i,
            Err(e) => {
                self.notice(Notice::Csv(e));
                return Ok(());
            }
        };
        let at = now();
        let mut keys = HashSet::new();
        self.store.batch(|store| {
            for login in &import.logins {
                let site_key = self.catalog.site_key(&login.host);
                keys.insert(site_key.clone());
                store.add_finding(&Finding {
                    site_key,
                    source: Source::Passwords,
                    identity_id: mine.get(&login.username.to_lowercase()).copied(),
                    url: None,
                    item: String::new(),
                    ownership: Ownership::Mine,
                    sensitive: false,
                    first_seen: at,
                })?;
            }
            Ok(())
        })?;
        self.csv = Some(path);
        self.emit(Event::CsvImported { sites: keys.len(), others: import.others });
        Ok(())
    }

    // --- Scheda ricostruita ---

    fn proofs(&self) -> Vec<String> {
        self.store.setting("proofs").and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    fn rebuild(&mut self, emails: &[String], usernames: Vec<String>) -> rusqlite::Result<()> {
        let identities = self.store.identities()?;
        // Le email non verificate restano fuori: potrebbero essere di un'altra persona.
        let mine: Vec<&Identity> = identities
            .iter()
            .filter(|i| i.kind == Kind::Email && i.verified_at.is_some() && emails.contains(&i.value))
            .collect();
        if mine.is_empty() {
            self.notice(Notice::NeedVerification);
            return Ok(());
        }
        let code = match self.store.setting("proof-code") {
            Some(c) => c,
            None => {
                let random: String = new_key().iter().take(4).map(|b| format!("{b:02x}")).collect();
                let code = format!("prospicio-{random}");
                self.store.set_setting("proof-code", &code)?;
                code
            }
        };
        let breaches = self.store.breaches()?;
        let leaks = breaches.iter().filter(|(id, _)| mine.iter().any(|i| i.id == *id));
        let start = dossier::Start {
            leaks: leaks.flat_map(|(_, b)| dossier::from_breach(b)).collect(),
            emails: mine.iter().map(|i| i.value.clone()).collect(),
            usernames,
            proofs: self.proofs(),
            code,
        };
        let (net, tx) = (self.config.net.clone(), self.internal.clone());
        tokio::spawn(async move {
            let _ = tx.send(Internal::Rebuilt(dossier::rebuild(&net, start).await));
        });
        Ok(())
    }

    fn english(&self) -> bool {
        match self.store.setting("english").as_deref() {
            Some("1") => true,
            Some("0") => false,
            _ => system_english(),
        }
    }

    // --- Pratiche ---

    fn open_case(&mut self, site_key: String, kind: CaseKind) -> rusqlite::Result<i64> {
        let same = |c: &Case| c.site_key == site_key && c.kind == kind && c.state != State::Done;
        if let Some(c) = self.store.cases()?.iter().find(|c| same(c)) {
            return Ok(c.id);
        }
        let address = self.entry(&site_key).and_then(|e| e.email.clone());
        let english = self.english();
        let mut case = Case::new(site_key, kind, CaseData { address, english, ..CaseData::default() });
        self.store.save_case(&mut case)?;
        self.store.log_event(case.id, now(), case.state)?;
        Ok(case.id)
    }

    fn act(&mut self, id: i64, action: Action, change: impl FnOnce(&mut CaseData)) -> rusqlite::Result<()> {
        let Some(mut case) = self.store.cases()?.into_iter().find(|c| c.id == id) else {
            return Ok(());
        };
        if case.apply(action, now()) {
            change(&mut case.data);
            self.store.save_case(&mut case)?;
            self.store.log_event(id, now(), case.state)?;
        }
        self.dirty = true;
        Ok(())
    }

    /// Registra da quali caselle è partita. La prima volta avvia i termini, poi aggiunge soltanto.
    fn mark_sent(
        &mut self,
        id: i64,
        to: String,
        english: Option<bool>,
        from: Vec<String>,
    ) -> rusqlite::Result<()> {
        let Some(mut case) = self.case(id)?.filter(Case::is_waiting) else {
            return self.act(id, Action::MarkSent, |d| {
                d.address = Some(to);
                d.english = english.unwrap_or(d.english);
                d.sent_from = from;
            });
        };
        case.data.sent_from.extend(from);
        self.store.save_case(&mut case)?;
        self.dirty = true;
        Ok(())
    }

    fn tick_cases(&mut self) -> rusqlite::Result<()> {
        for mut case in self.store.cases()? {
            if case.tick(now()) {
                self.store.save_case(&mut case)?;
                self.store.log_event(case.id, now(), case.state)?;
                self.dirty = true;
            }
        }
        Ok(())
    }

    /// Email e username con cui il sito è stato trovato.
    fn linked(&self, site_key: &str) -> rusqlite::Result<Vec<Identity>> {
        let ids: HashSet<i64> = self
            .store
            .findings()?
            .iter()
            .filter(|f| f.site_key == site_key)
            .filter_map(|f| f.identity_id)
            .collect();
        let mut list = self.store.identities()?;
        list.retain(|i| ids.contains(&i.id) && matches!(i.kind, Kind::Email | Kind::Username));
        Ok(list)
    }

    /// Email e username collegati al sito; in mancanza, le email verificate.
    fn identifiers(&self, site_key: &str) -> rusqlite::Result<Vec<String>> {
        let mut out: Vec<String> = self.linked(site_key)?.into_iter().map(|i| i.value).collect();
        if out.is_empty() {
            let identities = self.store.identities()?;
            out = identities.iter().filter(|i| i.verified_at.is_some()).map(|i| i.value.clone()).collect();
        }
        Ok(out)
    }

    /// Casella da cui scrivere: meglio quella dell'indirizzo registrato sul sito.
    fn sender_for(&self, identifiers: &[String]) -> Option<Mailbox> {
        let list = self.mailboxes();
        list.iter().find(|m| identifiers.contains(&m.email)).or(list.first()).cloned()
    }

    /// Caselle da cui parte la richiesta, ed email collegate al sito che non ne hanno una.
    /// Una cancellazione parte da ogni email collegata: ogni account si riconosce dal suo mittente.
    fn senders(&self, case: &Case) -> rusqlite::Result<(Vec<Mailbox>, Vec<String>)> {
        let (mut ready, mut missing) = (Vec::new(), Vec::new());
        if case.kind == CaseKind::Delete {
            let mailboxes = self.mailboxes();
            for i in self.linked(&case.site_key)?.into_iter().filter(|i| i.kind == Kind::Email) {
                match mailboxes.iter().find(|m| m.email == i.value) {
                    Some(m) => ready.push(m.clone()),
                    None => missing.push(i.value),
                }
            }
        }
        if ready.is_empty() {
            ready.extend(self.sender_for(&self.identifiers(&case.site_key)?));
        }
        // Una richiesta già in attesa non riparte dalle caselle che l'hanno inviata.
        if case.is_waiting() {
            ready.retain(|m| !case.data.sent_from.contains(&m.email));
        }
        Ok((ready, missing))
    }

    fn case(&self, id: i64) -> rusqlite::Result<Option<Case>> {
        Ok(self.store.cases()?.into_iter().find(|c| c.id == id))
    }

    /// Indirizzo già usato nella pratica o presente nel catalogo.
    fn known_contact(&mut self, case: &Case) -> Option<Contact> {
        let email = case.data.address.clone().filter(|a| !a.trim().is_empty());
        let email = email.or_else(|| self.entry(&case.site_key)?.email.clone())?;
        Some(Contact { email, sure: true, page: None })
    }

    fn look_for_contact(&mut self, id: i64, site_key: String) -> rusqlite::Result<()> {
        let Some(case) = self.case(id)? else { return Ok(()) };
        let known = self.known_contact(&case);
        let home = format!("https://{site_key}/");
        let page = self.entry(&site_key).map_or_else(|| home.clone(), |e| e.url.clone());
        let (net, tx) = (self.config.net.clone(), self.internal.clone());
        tokio::spawn(async move {
            let plan = contact::plan(&net, &site_key, &home, &page, known).await;
            let _ = tx.send(Internal::Planned { case: id, site_key, plan });
        });
        Ok(())
    }

    /// Invia senza chiedere solo se la persona lo ha scelto, l'indirizzo è sicuro e la richiesta è la prima.
    fn send_alone(&mut self, id: i64, plan: &Plan) -> rusqlite::Result<bool> {
        let Some(contact) = plan.contact.as_ref().filter(|c| c.sure) else { return Ok(false) };
        let Some(case) = self.case(id)? else { return Ok(false) };
        let first = matches!(case.state, State::Todo | State::InProgress) && case.sent_at.is_none();
        if !first || self.store.setting("auto-send").as_deref() != Some("1") {
            return Ok(false);
        }
        let english = case.data.english;
        if self.senders(&case)?.0.is_empty() {
            return Ok(false);
        }
        let draft = self.write(&case, english, &contact.email)?;
        self.send_draft(id, draft, english)?;
        Ok(true)
    }

    /// Testo completo della richiesta, uguale per tutte le caselle.
    fn write(&self, case: &Case, english: bool, to: &str) -> rusqlite::Result<Draft> {
        let identifiers = self.identifiers(&case.site_key)?;
        let identities = self.store.identities()?;
        let name = identities.iter().find(|i| i.kind == Kind::Name).map_or("", |i| i.value.as_str());
        let sent = case.sent_at.filter(|_| case.state == State::Expired).map(date_text);
        let facts = Facts {
            site: &self.catalog.display_name(&case.site_key),
            identifiers: &identifiers,
            name,
            page: case.data.url.as_deref(),
            reminder_of: sent.as_deref(),
            english,
        };
        Ok(draft(case.kind, &facts, to))
    }

    fn prepare(&mut self, id: i64, english: bool) -> rusqlite::Result<()> {
        let Some(case) = self.case(id)? else { return Ok(()) };
        let planned = self.plans.get(&case.site_key).cloned();
        let contact = self.known_contact(&case).or_else(|| planned.as_ref()?.contact.clone());
        let to = contact.map(|c| c.email).unwrap_or_default();
        let draft = self.write(&case, english, &to)?;
        let (from, missing) = self.senders(&case)?;
        let from = from.into_iter().map(|m| m.email).collect();
        let search = to.is_empty() && planned.is_none();
        self.emit(Event::DraftReady { case: id, draft, english, from, missing });
        // Il testo si può già leggere mentre Prospicio cerca il destinatario.
        if search {
            self.look_for_contact(id, case.site_key)?;
        }
        Ok(())
    }

    fn send_draft(&self, id: i64, draft: Draft, english: bool) -> rusqlite::Result<()> {
        let Some(case) = self.case(id)? else { return Ok(()) };
        let senders: Vec<(Option<Secret>, Mailbox)> =
            self.senders(&case)?.0.into_iter().map(|m| (self.password(&m.email), m)).collect();
        let tx = self.internal.clone();
        tokio::spawn(async move {
            let (mut sent, mut failed) = (Vec::new(), Vec::new());
            for (password, m) in senders {
                let ok = match password {
                    Some(p) => send::smtp(&m.hosts, &m.email, &p, &draft).await.is_ok(),
                    None => false,
                };
                if ok { sent.push(m.email) } else { failed.push(m.email) }
            }
            let _ = tx.send(Internal::Sent { case: id, to: draft.to, english, sent, failed });
        });
        Ok(())
    }

    fn recheck(&mut self, id: i64) -> rusqlite::Result<()> {
        let Some(case) = self.store.cases()?.into_iter().find(|c| c.id == id && c.state == State::ToVerify)
        else {
            return Ok(());
        };
        let names: HashMap<i64, String> =
            self.store.identities()?.into_iter().map(|i| (i.id, i.value)).collect();
        let targets: Vec<(usize, String)> = self
            .store
            .findings()?
            .iter()
            .filter(|f| f.site_key == case.site_key && f.source == Source::Username)
            .filter_map(|f| {
                let index = self.user_sites.iter().position(|s| s.name == f.item)?;
                Some((index, names.get(&f.identity_id?)?.clone()))
            })
            .collect();
        let (sites, net, gate, tx) =
            (self.user_sites.clone(), self.config.net.clone(), self.gate.clone(), self.internal.clone());
        tokio::spawn(async move {
            let mut outcome = Outcome::NotFound;
            if targets.is_empty() {
                outcome = Outcome::Unverifiable(crate::scan::Reason::Unexpected);
            }
            // Basta un profilo ancora presente; un sito che non risponde non prova la cancellazione.
            for (index, name) in targets {
                match sites[index].check(&net, &gate, &name, &mut None).await {
                    Outcome::Found => {
                        outcome = Outcome::Found;
                        break;
                    }
                    Outcome::NotFound => {}
                    other => outcome = other,
                }
            }
            let _ = tx.send(Internal::Rechecked { case: id, outcome });
        });
        Ok(())
    }

    // --- Newsletter ---

    fn unsubscribe(&mut self, hosts: &[String]) -> rusqlite::Result<()> {
        let sender = self.sender_for(&[]).and_then(|m| Some((self.password(&m.email)?, m)));
        let list: Vec<Newsletter> = self
            .store
            .newsletters()?
            .into_iter()
            .filter(|n| hosts.contains(&n.host) && n.left_at.is_none() && n.links.is_some())
            .collect();
        let (net, tx) = (self.config.net.clone(), self.internal.clone());
        let mut background = Vec::new();
        for n in list {
            let links = n.links.unwrap_or_default();
            if links.one_click.is_none() && (links.mailto.is_none() || sender.is_none()) {
                // Serve la persona: si apre la pagina, oppure il programma di posta.
                if let Some(link) = links.page.or(links.mailto) {
                    self.emit(Event::OpenUrl(link));
                }
                continue;
            }
            background.push((n.host, links));
        }
        if background.is_empty() {
            return Ok(());
        }
        tokio::spawn(async move {
            let (mut done, mut failed) = (0, 0);
            for (host, links) in background {
                let mut ok = false;
                if let Some(url) = &links.one_click {
                    ok = send::one_click(&net, url).await;
                }
                if !ok
                    && let Some(draft) = links.mailto.as_deref().and_then(send::draft_from_mailto)
                    && let Some((password, m)) = &sender
                {
                    ok = send::smtp(&m.hosts, &m.email, password, &draft).await.is_ok();
                }
                if ok {
                    done += 1
                } else {
                    failed += 1
                }
                let _ = tx.send(Internal::Unsubscribed { host, ok });
            }
            let _ = tx.send(Internal::UnsubscribeDone { done, failed });
        });
        Ok(())
    }

    // --- Istantanea ed esportazione ---

    fn publish(&mut self) -> rusqlite::Result<()> {
        let snapshot = self.snapshot()?;
        self.emit(Event::Snapshot(Arc::new(snapshot)));
        Ok(())
    }

    fn snapshot(&mut self) -> rusqlite::Result<Snapshot> {
        let identities = self.store.identities()?;
        let names: HashMap<i64, String> = identities.iter().map(|i| (i.id, i.value.clone())).collect();
        let cases = self.store.cases()?;
        let findings = self.store.findings()?;
        let linked: HashSet<(String, i64)> =
            findings.iter().filter_map(|f| Some((f.site_key.clone(), f.identity_id?))).collect();

        let mut order: Vec<String> = Vec::new();
        let mut groups: HashMap<String, Vec<Finding>> = HashMap::new();
        for f in findings {
            if !groups.contains_key(&f.site_key) {
                order.push(f.site_key.clone());
            }
            groups.entry(f.site_key.clone()).or_default().push(f);
        }
        let recheckable: HashSet<String> = groups
            .iter()
            .filter(|(_, l)| l.iter().any(|f| f.source == Source::Username))
            .map(|(k, _)| k.clone())
            .collect();
        let mut sites = Vec::with_capacity(order.len());
        for key in order {
            let list = groups.remove(&key).unwrap_or_default();
            // Chi spedisce newsletter per altri non è un account, anche se una vecchia ricerca lo ha salvato.
            if is_relay(&key) && list.iter().all(|f| f.source == Source::Mailbox) {
                continue;
            }
            let entry = self.entry(&key);
            let about = |c: &&Case| c.site_key == key && c.kind == CaseKind::Delete;
            let open = cases.iter().filter(about).find(|c| c.state != State::Done).map(|c| c.id);
            let deleted = open.is_none() && cases.iter().any(|c| about(&c) && c.state == State::Done);
            let ownership = if list.iter().any(|f| f.ownership == Ownership::Mine) {
                Ownership::Mine
            } else if list.iter().all(|f| f.ownership == Ownership::NotMine) {
                Ownership::NotMine
            } else {
                Ownership::Unknown
            };
            sites.push(SiteRow {
                name: entry.as_ref().map_or_else(|| key.clone(), |e| e.name.clone()),
                certainty: list.iter().map(|f| certainty(f.source)).max().unwrap_or(Certainty::ToCheck),
                sensitive: list.iter().any(|f| f.sensitive),
                primary: primary(ownership, open, deleted, entry.as_deref()),
                reasons: list
                    .into_iter()
                    .map(|f| Reason {
                        source: f.source,
                        identity: f.identity_id.and_then(|i| names.get(&i).cloned()),
                        url: f.url,
                    })
                    .collect(),
                ownership,
                deleted,
                entry,
                key,
            });
        }

        let mut breaches: Vec<BreachRow> = Vec::new();
        for (id, breach) in self.store.breaches()? {
            let email = names.get(&id).cloned().unwrap_or_default();
            if let Some(row) = breaches.iter_mut().find(|r| r.breach.name == breach.name) {
                row.emails.push(email);
            } else {
                let site_key = host_of(&breach.domain).map(|h| self.catalog.site_key(&h));
                breaches.push(BreachRow { breach, emails: vec![email], site_key });
            }
        }

        let mut events: HashMap<i64, Vec<(i64, State)>> = HashMap::new();
        for (case, at, state) in self.store.events()? {
            events.entry(case).or_default().push((at, state));
        }
        let mailboxes: Vec<String> = self.mailboxes().into_iter().map(|m| m.email).collect();
        let boxes: Vec<&Identity> =
            identities.iter().filter(|i| i.kind == Kind::Email && mailboxes.contains(&i.value)).collect();
        let unsent = |c: &Case| -> Vec<String> {
            let from = &c.data.sent_from;
            // Senza un invio registrato non si sa da dove è partita: non si propone nulla.
            if c.kind != CaseKind::Delete || !c.is_waiting() || from.is_empty() {
                return Vec::new();
            }
            let left = boxes.iter().filter(|i| linked.contains(&(c.site_key.clone(), i.id)));
            left.filter(|i| !from.contains(&i.value)).map(|i| i.value.clone()).collect()
        };
        let case_rows = cases
            .into_iter()
            .map(|case| CaseRow {
                name: self.catalog.display_name(&case.site_key),
                entry: self.entry(&case.site_key),
                recheckable: case.kind == CaseKind::Delete && recheckable.contains(&case.site_key),
                unsent: unsent(&case),
                events: events.remove(&case.id).unwrap_or_default(),
                case,
            })
            .collect();

        let newsletters = self
            .store
            .newsletters()?
            .into_iter()
            .map(|item| {
                let way = match &item.links {
                    Some(l) if l.one_click.is_some() => Way::OneClick,
                    Some(l) if l.mailto.is_some() && !mailboxes.is_empty() => Way::Mail,
                    Some(_) => Way::Page,
                    None => Way::None,
                };
                NewsletterRow { item, way }
            })
            .collect();

        let groups = self.store.setting("groups").and_then(|t| serde_json::from_str(&t).ok());

        Ok(Snapshot {
            groups: groups.unwrap_or_default(),
            verified: self.store.has_verified_email()?,
            enabled: self.enabled(),
            english: self.english(),
            mailboxes,
            hibp_key: self.hibp_key().is_some(),
            google: self.config.google.is_some(),
            auto_send: self.store.setting("auto-send").as_deref() == Some("1"),
            sites,
            breaches,
            newsletters,
            cases: case_rows,
            summary: self.store.setting("summary").and_then(|t| serde_json::from_str(&t).ok()),
            resumable: self.resumable && self.scan.is_none(),
            identities,
        })
    }

    fn export(&mut self) -> rusqlite::Result<String> {
        let mut out = String::from("# Pratiche di Prospicio\n");
        for (title, group) in
            [("Tocca a te", Group::YourTurn), ("In attesa", Group::Waiting), ("Concluse", Group::Closed)]
        {
            out.push_str(&format!("\n## {title}\n\n"));
            for c in self.store.cases()?.iter().filter(|c| c.state.group() == group) {
                let what = match c.kind {
                    CaseKind::Delete => "cancellazione",
                    CaseKind::Access => "accesso ai dati",
                    CaseKind::Page => "rimozione di una pagina",
                };
                out.push_str(&format!("- **{}**: {what}", self.catalog.display_name(&c.site_key)));
                if let Some(at) = c.sent_at {
                    out.push_str(&format!(", inviata il {}", date_text(at)));
                }
                if let (Some(at), Group::Waiting) = (c.due_at, group) {
                    out.push_str(&format!(", risposta attesa entro il {}", date_text(at)));
                }
                if let (Some(at), Some(by)) = (c.closed_at, c.closed_by) {
                    let how = if by == ClosedBy::Check { "verificata" } else { "confermata da te" };
                    out.push_str(&format!(", conclusa il {} ({how})", date_text(at)));
                }
                out.push('\n');
            }
        }
        Ok(out)
    }

    fn wipe(&mut self) {
        if let Some(scan) = self.scan.take() {
            scan.abort();
        }
        for m in self.mailboxes() {
            let _ = self.config.vault.delete(&mailbox_secret(&m.email));
        }
        let _ = self.config.vault.delete(HIBP_NAME);
        let _ = self.config.vault.delete(KEY_NAME);
        // Chiude l'archivio prima di eliminarne i file.
        if let Ok(empty) = Store::in_memory(&new_key()) {
            self.store = empty;
        }
        let path = db_path(&self.config.dir);
        for suffix in ["", "-wal", "-shm"] {
            let mut file = path.clone().into_os_string();
            file.push(suffix);
            let _ = std::fs::remove_file(file);
        }
        self.progress = Progress::default();
        self.resumable = false;
        self.csv = None;
        self.plans.clear();
        self.deleting.clear();
        if path.exists() {
            self.notice(Notice::Storage("impossibile eliminare l'archivio".into()));
            return;
        }
        match open_store(&self.config.dir, self.config.vault.as_ref()) {
            Ok(store) => {
                self.store = store;
                self.emit(Event::Progress(self.progress));
                self.emit(Event::Wiped);
            }
            Err(e) => self.notice(Notice::Storage(e)),
        }
    }
}

async fn read_mailbox(m: &Mailbox, password: &str) -> Result<Vec<MailSender>, MailError> {
    let mut imap = mailbox::connect(&m.hosts.imap).await?;
    imap.login(&m.email, password).await?;
    let mut collector = Collector::default();
    imap.headers(|block| collector.add(block), |_| {}).await?;
    imap.logout().await;
    Ok(collector.finish())
}

fn certainty(source: Source) -> Certainty {
    match source {
        Source::Username => Certainty::ToCheck,
        Source::Email => Certainty::Likely,
        _ => Certainty::Certain,
    }
}

pub fn primary(ownership: Ownership, open: Option<i64>, deleted: bool, entry: Option<&Entry>) -> Primary {
    match (ownership, open) {
        _ if deleted => Primary::Nothing,
        (Ownership::NotMine, _) => Primary::Nothing,
        (_, Some(id)) => Primary::Follow(id),
        (Ownership::Unknown, None) => Primary::AskOwner,
        (Ownership::Mine, None) => match entry {
            Some(e) if e.difficulty == Difficulty::Impossible => Primary::HowTo,
            Some(e) if e.difficulty == Difficulty::Hard && e.email.is_some() => Primary::Request,
            _ => Primary::Delete,
        },
    }
}

pub fn date_text(ts: i64) -> String {
    let (y, m, d) = civil(ts);
    format!("{d:02}/{m:02}/{y}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::MemoryVault;

    #[test]
    fn language_preference_survives_reopening() {
        let dir = std::env::temp_dir().join(format!("prospicio-language-{}", std::process::id()));
        let config = Config {
            dir: dir.clone(),
            vault: Arc::new(MemoryVault::default()),
            net: Net::loopback().unwrap(),
            user_sites: vec![],
            email_sites: vec![],
            google: None,
            wake: Arc::new(|| {}),
        };
        let (tx, _events) = channel();

        let e = Engine::new(config, tx).unwrap();
        assert_eq!(e.english(), system_english());
        e.store.set_setting("english", "1").unwrap();
        assert!(e.english());
        e.store.set_setting("english", "0").unwrap();
        assert!(!e.english());
        let reopened = open_store(&dir, e.config.vault.as_ref()).unwrap();
        assert_eq!(reopened.setting("english").as_deref(), Some("0"));
        drop(reopened);
        drop(e);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_deletion_leaves_from_every_linked_mailbox_and_only_once_from_each() {
        let dir = std::env::temp_dir().join(format!("prospicio-caselle-{}", std::process::id()));
        let config = Config {
            dir: dir.clone(),
            vault: Arc::new(MemoryVault::default()),
            net: Net::loopback().unwrap(),
            user_sites: vec![],
            email_sites: vec![],
            google: None,
            wake: Arc::new(|| {}),
        };
        let (tx, _events) = channel();
        let mut e = Engine::new(config, tx).unwrap();
        let hosts = Hosts { imap: "127.0.0.1".into(), smtp: "127.0.0.1".into(), smtp_port: 1 };
        let emails = ["uno@esempio.it", "due@esempio.it", "tre@esempio.it", "estranea@esempio.it"];
        for email in emails {
            e.store.set_verified(email, 1).unwrap();
        }
        // La terza è collegata al sito ma non ha una casella, la quarta non è collegata al sito.
        let boxes = [emails[3], emails[0], emails[1]];
        let boxes: Vec<Mailbox> =
            boxes.iter().map(|m| Mailbox { email: m.to_string(), hosts: hosts.clone() }).collect();
        e.save_mailboxes(&boxes).unwrap();
        for (i, source) in
            e.store.identities().unwrap().iter().zip([Source::Email, Source::Passwords, Source::Breach])
        {
            let finding = Finding {
                site_key: "negozio.example".into(),
                source,
                identity_id: Some(i.id),
                url: None,
                item: String::new(),
                ownership: Ownership::Mine,
                sensitive: false,
                first_seen: 1,
            };
            e.store.add_finding(&finding).unwrap();
        }
        let from = |e: &Engine, id| -> Vec<String> {
            let case = e.case(id).unwrap().unwrap();
            e.senders(&case).unwrap().0.into_iter().map(|m| m.email).collect()
        };

        let id = e.open_case("negozio.example".into(), CaseKind::Delete).unwrap();
        let case = e.case(id).unwrap().unwrap();
        assert_eq!(from(&e, id), emails[..2]);
        assert_eq!(e.senders(&case).unwrap().1, emails[2..3]);
        let body = e.write(&case, false, "privacy@negozio.example").unwrap().body;
        assert!(emails[..3].iter().all(|m| body.contains(m)) && !body.contains(emails[3]));

        // Una casella accetta e l'altra no: la pratica è inviata, ma resta da spedire la seconda.
        let sent = |ok: &str, no: &[&str]| Internal::Sent {
            case: id,
            to: "privacy@negozio.example".into(),
            english: false,
            sent: vec![ok.into()],
            failed: no.iter().map(|m| m.to_string()).collect(),
        };
        e.internal_one(sent(emails[0], &emails[1..2])).unwrap();
        assert_eq!(e.case(id).unwrap().unwrap().state, State::Sent);
        assert_eq!(from(&e, id), emails[1..2]);
        assert_eq!(e.snapshot().unwrap().cases[0].unsent, emails[1..2]);
        e.internal_one(sent(emails[1], &[])).unwrap();
        assert!(from(&e, id).is_empty());
        assert!(e.snapshot().unwrap().cases[0].unsent.is_empty());

        // Una richiesta di accesso parte da una casella sola.
        let access = e.open_case("negozio.example".into(), CaseKind::Access).unwrap();
        assert_eq!(from(&e, access).len(), 1);
        drop(e);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
