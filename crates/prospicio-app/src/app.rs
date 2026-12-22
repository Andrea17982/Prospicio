//! Stato dell'interfaccia, messaggi con il motore e finestre sovrapposte.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use prospicio_core::engine::{Command, Event, Handle, Notice, Primary, Progress, Snapshot};
use prospicio_core::identity::Kind;
use prospicio_core::removal::cases::{Action, CaseKind};
use prospicio_core::removal::catalog::Difficulty;
use prospicio_core::removal::templates::Draft;
use prospicio_core::sources::mailbox::{Hosts, MailError, Provider, provider};
use prospicio_core::sources::passwords::CsvError;
use rust_glass::Waker;
use rust_glass::prelude::*;
use zeroize::Zeroizing;

use crate::i18n::{Text, text};
use crate::pages::{self, Page, accounts};
use crate::platform::{Preferences, open_link, preferences};
use crate::theme::{self, Ink};
use crate::widgets::{action_bar, danger, primary, quiet};

pub const PAGE_KEYS: [&str; 5] = ["search", "accounts", "breaches", "web", "cases"];
const SEARCH: usize = 0;
const ACCOUNTS: usize = 1;
const CASES: usize = 4;
pub const ICON_RGBA: &[u8] = include_bytes!("../../../assets/prospicio.rgba");

/// Ciò che una pagina chiede di fare.
pub enum Act {
    Send(Command),
    Toast(Icon, String),
    Verify(String),
    Site(String),
    ShowCase(i64),
    Compose(i64),
    History(i64, bool),
    Open(String),
    /// Ricerca con dati personali nell'indirizzo: la prima volta chiede conferma.
    OpenSearch(String),
    PickCsv,
    Settings,
}

/// Stato delle pagine, separato dalle finestre sovrapposte.
#[derive(Default)]
pub struct View {
    pub input: String,
    /// Il campo dei dati aveva il fuoco nel fotogramma precedente.
    pub typing: bool,
    pub kind: usize,
    pub segment: usize,
    pub filter: String,
    pub selected: HashSet<String>,
    pub revealed: HashSet<String>,
    pub engine: usize,
    pub page_url: String,
    pub history: Option<i64>,
}

#[derive(Default)]
pub struct Verify {
    pub open: bool,
    pub email: String,
    pub password: Zeroizing<String>,
    pub imap: String,
    pub smtp: String,
    pub remember: bool,
    pub busy: bool,
    pub error: Option<MailError>,
    pub then_search: bool,
}

#[derive(Default)]
pub struct Compose {
    pub open: bool,
    pub case: i64,
    pub draft: Draft,
    pub language: usize,
    pub from: Option<String>,
    pub busy: bool,
    pub failed: bool,
}

struct Confirm {
    title: String,
    body: String,
    button: &'static str,
    destructive: bool,
    acts: Vec<Act>,
    search_warning: bool,
}

enum After {
    Browse(String),
    Compose,
}

/// Esito delle finestre di dialogo, aperte fuori dal thread grafico.
enum Picked {
    Csv(PathBuf),
    Eml(PathBuf, Vec<u8>),
    Export(PathBuf),
}

pub struct Prospicio {
    pub engine: Option<Handle>,
    starter: Option<Box<dyn FnOnce(Option<Waker>) -> Handle>>,
    pub snap: Arc<Snapshot>,
    pub progress: Progress,
    pub page: usize,
    pub view: View,
    pub rows: accounts::Rows,
    pub site: Option<String>,
    pub site_open: bool,
    pub verify: Verify,
    pub compose: Compose,
    pub settings_open: bool,
    hibp_key: Zeroizing<String>,
    confirm: Option<Confirm>,
    confirm_open: bool,
    after: Option<After>,
    csv: (usize, usize),
    csv_open: bool,
    search_warned: bool,
    files: (Sender<Picked>, Receiver<Picked>),
    logo: Option<ImageId>,
    pub prefs: Preferences,
    /// Preferenze fissate per le schermate, invece di seguire Windows.
    pub pinned: bool,
    prefs_at: f64,
}

pub fn difficulty_name(t: &Text, d: Difficulty) -> &'static str {
    match d {
        Difficulty::Easy => t.easy,
        Difficulty::Medium => t.medium,
        Difficulty::Hard => t.hard,
        Difficulty::Limited => t.limited,
        Difficulty::Impossible => t.impossible,
    }
}

impl Prospicio {
    pub fn new(page: usize, starter: Option<Box<dyn FnOnce(Option<Waker>) -> Handle>>) -> Self {
        Prospicio {
            engine: None,
            starter,
            snap: Arc::default(),
            progress: Progress::default(),
            page,
            view: View::default(),
            rows: accounts::Rows::default(),
            site: None,
            site_open: false,
            verify: Verify::default(),
            compose: Compose::default(),
            settings_open: false,
            hibp_key: Zeroizing::default(),
            confirm: None,
            confirm_open: false,
            after: None,
            csv: (0, 0),
            csv_open: false,
            search_warned: false,
            files: channel(),
            logo: None,
            prefs: preferences(),
            pinned: false,
            prefs_at: 0.0,
        }
    }

    fn t(&self) -> &'static Text {
        text(self.snap.english)
    }

    fn send(&self, command: Command) {
        if let Some(e) = &self.engine {
            e.send(command);
        }
    }

    fn poll(&mut self, ctx: &mut Context) {
        let events: Vec<Event> = self.engine.iter().flat_map(|e| e.events.try_iter()).collect();
        let t = self.t();
        for event in events {
            match event {
                Event::Snapshot(s) => self.snap = s,
                Event::Progress(p) => {
                    if self.progress.running && !p.running && p.found > 0 {
                        self.page = ACCOUNTS;
                    }
                    self.progress = p;
                }
                Event::Verified(result) => {
                    self.verify.busy = false;
                    match result {
                        Ok(_) => {
                            let search = self.verify.then_search;
                            self.verify = Verify::default();
                            ctx.toast(Some(Icon::Check), t.verified_ok);
                            if search {
                                self.send(Command::StartScan);
                            }
                        }
                        Err(e) => self.verify.error = Some(e),
                    }
                }
                Event::CsvImported { sites, others } => {
                    self.csv = (sites, others);
                    self.csv_open = true;
                }
                Event::CaseOpened(id) => match self.after.take() {
                    Some(After::Browse(url)) => {
                        self.send(Command::CaseAction(id, Action::Start));
                        open_link(&url);
                        self.page = CASES;
                    }
                    Some(After::Compose) | None => self.prepare(id),
                },
                Event::DraftReady { case, mut draft, english, from } => {
                    // Cambiare lingua rigenera il testo ma conserva il destinatario scritto a mano.
                    let old = &self.compose;
                    if old.open && old.case == case && !old.draft.to.trim().is_empty() {
                        draft.to.clone_from(&old.draft.to);
                    }
                    let language = usize::from(english);
                    self.compose =
                        Compose { open: true, case, draft, language, from, busy: false, failed: false };
                }
                Event::MailSent(result) => {
                    self.compose.busy = false;
                    self.compose.failed = result.is_err();
                    if result.is_ok() {
                        self.compose.open = false;
                        self.page = CASES;
                        ctx.toast(Some(Icon::Check), t.sent_ok);
                    }
                }
                Event::OpenUrl(url) => {
                    open_link(&url);
                }
                Event::Notice(n) => self.notice(ctx, n),
                Event::Wiped => {
                    self.view = View::default();
                    ctx.toast(Some(Icon::Check), t.n_wiped);
                }
            }
        }
        while let Ok(picked) = self.files.1.try_recv() {
            match picked {
                Picked::Csv(path) => self.send(Command::ImportCsv(path)),
                Picked::Export(path) => self.send(Command::Export(path)),
                Picked::Eml(path, data) => {
                    let ok = std::fs::write(path, data).is_ok();
                    let icon = if ok { Icon::Check } else { Icon::Warning };
                    ctx.toast(Some(icon), if ok { t.saved } else { t.n_failed });
                }
            }
        }
    }

    fn notice(&self, ctx: &mut Context, n: Notice) {
        let t = self.t();
        let (icon, message) = match n {
            Notice::NeedVerification => (Icon::Info, t.n_verify.to_string()),
            Notice::NothingToSearch => (Icon::Info, t.n_nothing.into()),
            Notice::Duplicates(_) => (Icon::Info, t.n_dup.into()),
            Notice::BadHibpKey => (Icon::Warning, t.n_badkey.into()),
            Notice::HibpUnavailable => (Icon::Warning, t.n_hibp.into()),
            Notice::MailboxFailed(_) => (Icon::Warning, t.n_mail.into()),
            Notice::CannotCheckNow => (Icon::Info, t.n_check.into()),
            Notice::Unsubscribed { done, failed: 0 } => (Icon::Check, format!("{}: {done}", t.n_unsub)),
            Notice::Unsubscribed { done, failed } => {
                (Icon::Warning, format!("{}: {done} · {failed} {}", t.n_unsub, t.n_unsub_fail))
            }
            Notice::Csv(CsvError::Unreadable) => (Icon::Warning, t.n_csv_read.into()),
            Notice::Csv(CsvError::UnknownFormat) => (Icon::Warning, t.n_csv_fmt.into()),
            Notice::CsvDeleted(true) => (Icon::Check, t.n_csv_del.into()),
            Notice::CsvDeleted(false) => (Icon::Warning, t.n_csv_del_no.into()),
            Notice::Exported(true) => (Icon::Check, t.n_exported.into()),
            Notice::Exported(false) => (Icon::Warning, t.n_failed.into()),
            Notice::Storage(e) => (Icon::Warning, format!("{}: {e}", t.n_storage)),
        };
        ctx.toast(Some(icon), message);
    }

    fn prepare(&self, case: i64) {
        let row = self.snap.cases.iter().find(|c| c.case.id == case);
        let english = row.map_or(self.snap.english, |c| c.case.data.english);
        self.send(Command::PrepareDraft { case, english });
    }

    fn dialog(&self, ctx: &Context, open: impl FnOnce() -> Option<Picked> + Send + 'static) {
        let (tx, waker) = (self.files.0.clone(), ctx.waker());
        std::thread::spawn(move || {
            if let Some(picked) = open() {
                let _ = tx.send(picked);
                if let Some(w) = waker {
                    w.wake();
                }
            }
        });
    }

    fn handle(&mut self, ctx: &mut Context, act: Act) {
        let t = self.t();
        match act {
            Act::Send(c) => self.send(c),
            Act::Toast(icon, message) => ctx.toast(Some(icon), message),
            Act::Verify(email) => self.open_verify(email, false),
            Act::Site(key) => {
                self.site = Some(key);
                self.site_open = true;
            }
            Act::ShowCase(id) => {
                self.view.history = Some(id);
                self.page = CASES;
                ctx.request_relayout();
            }
            Act::Compose(id) => self.prepare(id),
            Act::History(id, open) => self.view.history = open.then_some(id),
            Act::Open(url) => {
                open_link(&url);
            }
            Act::OpenSearch(url) => {
                if self.search_warned {
                    open_link(&url);
                } else {
                    self.ask(Confirm {
                        title: t.web_warn.into(),
                        body: t.web_warn_d.into(),
                        button: t.open,
                        destructive: false,
                        acts: vec![Act::Open(url)],
                        search_warning: true,
                    });
                }
            }
            Act::PickCsv => self.dialog(ctx, || {
                rfd::FileDialog::new().add_filter("CSV", &["csv"]).pick_file().map(Picked::Csv)
            }),
            Act::Settings => self.settings_open = true,
        }
    }

    fn ask(&mut self, confirm: Confirm) {
        self.confirm = Some(confirm);
        self.confirm_open = true;
    }

    fn open_verify(&mut self, email: String, then_search: bool) {
        self.verify = Verify { open: true, email, remember: true, then_search, ..Verify::default() };
    }

    fn start_search(&mut self) {
        let t = self.t();
        if !self.snap.verified {
            let first = self.snap.identities.iter().find(|i| i.kind == Kind::Email);
            self.open_verify(first.map(|i| i.value.clone()).unwrap_or_default(), true);
            return;
        }
        let short = self.snap.enabled.username
            && self.snap.identities.iter().any(|i| i.kind == Kind::Username && i.value.chars().count() < 4);
        if short {
            self.ask(Confirm {
                title: t.short_title.into(),
                body: t.short_d.into(),
                button: t.search,
                destructive: false,
                acts: vec![Act::Send(Command::StartScan)],
                search_warning: false,
            });
        } else {
            self.send(Command::StartScan);
        }
    }

    fn sidebar(&mut self, ctx: &mut Context, side: Rect) {
        let t = self.t();
        let nav = [
            (Icon::Search, t.nav_search),
            (Icon::User, t.nav_accounts),
            (Icon::Warning, t.nav_breaches),
            (Icon::Link, t.nav_web),
            (Icon::Layers, t.nav_cases),
        ];
        Panel::new("sidebar", side).padding(16.0).show(ctx, |ui| {
            let tc = ui.surface.text_color();
            ui.horizontal(|ui| {
                if let Some(logo) = self.logo {
                    ui.image(logo, vec2(36.0, 36.0), 0.0);
                }
                ui.styled_text("Prospicio", TextStyle::new(22.0).weight(Weight::Bold), tc);
            });
            ui.caption(t.tagline);
            ui.space(10.0);
            nav_list(ui, &mut self.page, &nav);
            let avail = ui.available();
            let bottom = Rect { min: vec2(avail.min.x, avail.max.y - 40.0), max: avail.max };
            ui.in_rect("side-bottom", bottom, |ui| {
                let width = ui.available_width();
                if ui.add(Button::new(t.settings).icon(Icon::Gear).width(width)).clicked() {
                    self.settings_open = true;
                }
            });
        });
    }

    fn bars(&mut self, ctx: &mut Context, main: Rect) {
        let t = self.t();
        match self.page {
            SEARCH if self.progress.running => {
                let p = self.progress;
                let detail = format!("{}/{} · {} {}", p.done, p.total, p.found, t.found);
                action_bar(ctx, main, t.searching, &detail, 280.0, |ui| {
                    ui.vertical(120.0, |ui| {
                        ui.space(14.0);
                        ui.progress(p.done as f32 / p.total.max(1) as f32);
                    });
                    if ui.add(Button::new(t.stop).width(140.0)).clicked() {
                        self.send(Command::StopScan);
                    }
                });
            }
            SEARCH => {
                let s = self.snap.clone();
                let has_data = !s.identities.is_empty();
                let title = if !has_data {
                    t.add_first
                } else if s.resumable {
                    t.interrupted
                } else if !s.verified {
                    t.verify_first
                } else {
                    t.ready
                };
                let detail = match s.summary {
                    _ if s.resumable => t.interrupted_d.to_string(),
                    Some(x) if x.checked > 0 && x.silent * 2 > x.checked => t.many_silent.into(),
                    Some(x) if x.checked > 0 => {
                        format!("{} {} {}, {} {}", t.checked, x.checked, t.sites_w, x.silent, t.silent)
                    }
                    _ => pages::search::count_text(&s, t),
                };
                let width = if s.resumable { 250.0 } else { 150.0 };
                action_bar(ctx, main, title, &detail, width, |ui| {
                    ui.add_enabled(has_data, |ui| {
                        if s.resumable && ui.add(Button::new(t.resume).width(110.0)).clicked() {
                            self.send(Command::ResumeScan);
                        }
                        if ui.add(primary(t.search).icon(Icon::Search).width(130.0)).clicked() {
                            self.start_search();
                        }
                    });
                });
            }
            ACCOUNTS if self.view.segment == accounts::NEWS => {
                let hosts = accounts::direct(&self.snap);
                if hosts.is_empty() {
                    return;
                }
                let detail = t.one_click_ready;
                action_bar(ctx, main, &format!("{} newsletter", hosts.len()), detail, 200.0, |ui| {
                    if ui.add(primary(t.unsubscribe_all).width(190.0)).clicked() {
                        self.ask(Confirm {
                            title: format!("{} ({})", t.unsub_confirm, hosts.len()),
                            body: t.unsub_confirm_d.into(),
                            button: t.unsubscribe_all,
                            destructive: false,
                            acts: vec![Act::Send(Command::Unsubscribe(hosts))],
                            search_warning: false,
                        });
                    }
                });
            }
            ACCOUNTS if !self.view.selected.is_empty() => {
                let title = format!("{} {}", self.view.selected.len(), t.selected);
                action_bar(ctx, main, &title, "", 290.0, |ui| {
                    if ui.add(Button::new(t.clear).plain().width(120.0)).clicked() {
                        self.view.selected.clear();
                    }
                    if ui.add(primary(t.make_cases).width(150.0)).clicked() {
                        let keys = self.view.selected.drain().collect();
                        self.send(Command::OpenCases(keys));
                        self.page = CASES;
                    }
                });
            }
            _ => {}
        }
    }

    fn site_sheet(&mut self, ctx: &mut Context, acts: &mut Vec<Act>) {
        let t = self.t();
        let snap = self.snap.clone();
        let Some(key) = self.site.clone() else { return };
        let row = snap.sites.iter().find(|r| r.key == key);
        let case = snap.cases.iter().find(|c| c.case.site_key == key);
        let entry = row.and_then(|r| r.entry.clone()).or_else(|| case.and_then(|c| c.entry.clone()));
        let name =
            row.map(|r| r.name.clone()).or_else(|| case.map(|c| c.name.clone())).unwrap_or(key.clone());
        let height = (ctx.screen.height() - 120.0).min(560.0);
        let mut open = self.site_open;
        let mut after = None;
        sheet(ctx, Id::new("site"), &mut open, 580.0, height, |ui| {
            ui.heading(&name);
            let level = entry.as_ref().map_or(t.unknown, |e| difficulty_name(t, e.difficulty));
            ui.secondary(&format!("{key} · {level}"));
            let body = (ui.available_height() - 104.0).max(120.0);
            ScrollArea::new().id("site-body").height(body).fade(12.0, 24.0).show(ui, |ui| {
                if let Some(r) = row {
                    ui.strong(t.found_by);
                    for reason in r.reasons.iter().take(8) {
                        let who = reason.identity.as_deref().unwrap_or_default();
                        ui.horizontal(|ui| {
                            ui.label(&format!("{} {who}", accounts::why(t, reason.source)));
                            if let Some(url) = &reason.url
                                && ui.add(quiet(t.open)).clicked()
                            {
                                acts.push(Act::Open(url.clone()));
                            }
                        });
                    }
                    ui.space(6.0);
                }
                ui.strong(t.steps);
                let mut steps: Vec<String> = Vec::new();
                let by_mail = row.is_some_and(|r| r.primary == Primary::Request);
                let note = entry.as_ref().and_then(|e| {
                    if snap.english {
                        e.notes.clone()
                    } else {
                        e.notes_it.clone().or_else(|| e.notes.clone())
                    }
                });
                match &entry {
                    Some(e) if e.difficulty == Difficulty::Impossible => steps.push(t.imp_text.into()),
                    _ if by_mail => steps.push(t.step_mail.into()),
                    _ => steps.push(t.step_open.into()),
                }
                match &note {
                    Some(n) => steps.push(n.clone()),
                    None if !by_mail => steps.push(t.step_find.into()),
                    None => {}
                }
                steps.push(t.step_back.into());
                for (n, step) in steps.iter().enumerate() {
                    ui.label(&format!("{}.  {step}", n + 1));
                }
                if note.is_some() && !snap.english && entry.as_ref().is_some_and(|e| e.notes_it.is_none()) {
                    ui.caption(t.english_notes);
                }
            });
            let page = entry.as_ref().map_or_else(
                || format!("https://{key}/"),
                |e| e.url_it.clone().filter(|_| !snap.english).unwrap_or_else(|| e.url.clone()),
            );
            let mail_first = entry.as_ref().is_some_and(|e| {
                e.difficulty == Difficulty::Impossible
                    || (e.difficulty == Difficulty::Hard && e.email.is_some())
            });
            ui.horizontal(|ui| {
                let half = (ui.available_width() - 10.0) / 2.0;
                let first = if mail_first { t.write_mail } else { t.open_page };
                let second = if mail_first { t.open_page } else { t.write_mail };
                if ui.add(primary(first).width(half)).clicked() {
                    after = Some((CaseKind::Delete, mail_first));
                }
                if ui.add(Button::new(second).width(half)).clicked() {
                    after = Some((CaseKind::Delete, !mail_first));
                }
            });
            ui.horizontal(|ui| {
                if ui.add(quiet(t.ask_origin)).clicked() {
                    after = Some((CaseKind::Access, true));
                }
                if row.is_some() && ui.add(quiet(t.not_mine)).clicked() {
                    let value = prospicio_core::store::Ownership::NotMine;
                    acts.push(Act::Send(Command::SetOwnership(vec![key.clone()], value)));
                    self.site_open = false;
                }
            });
            if let Some((kind, mail)) = after {
                self.after = Some(if mail { After::Compose } else { After::Browse(page) });
                self.send(Command::OpenCase { site_key: key.clone(), kind });
            }
        });
        self.site_open = open && self.site_open && after.is_none();
    }

    fn verify_modal(&mut self, ctx: &mut Context, acts: &mut Vec<Act>) {
        let t = self.t();
        let google = self.snap.google;
        let mut open = self.verify.open;
        let mut submit = false;
        let mut with_google = false;
        let v = &mut self.verify;
        modal(ctx, Id::new("verify"), &mut open, 460.0, |ui| {
            ui.subheading(t.verify_title);
            ui.secondary(t.verify_body);
            ui.space(4.0);
            let width = ui.available_width();
            ui.add(TextEdit::new(&mut v.email).hint(t.kind_email).icon(Icon::Mail).width(width));
            let kind = provider(&v.email.trim().to_lowercase());
            if kind == Provider::Unsupported {
                ui.label(t.ms_no);
            } else {
                ui.add(TextEdit::new(&mut v.password).hint(t.app_password).password().width(width));
                ui.caption(t.app_password_note);
                if let Provider::Known { help: Some(link), .. } = &kind
                    && ui.link(t.app_password_help).clicked()
                {
                    acts.push(Act::Open((*link).into()));
                }
                if kind == Provider::Unknown && v.email.contains('@') {
                    ui.add(TextEdit::new(&mut v.imap).hint(t.imap_host).width(width));
                    ui.add(TextEdit::new(&mut v.smtp).hint(t.smtp_host).width(width));
                }
                ui.toggle(&mut v.remember, t.remember);
                ui.caption(t.remember_d);
            }
            if let Some(e) = v.error {
                ui.strong(match e {
                    MailError::Login => t.err_login,
                    MailError::Network => t.err_network,
                    MailError::Protocol => t.err_protocol,
                });
            }
            if v.busy {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.secondary(t.verifying);
                });
            }
            if google && ui.add(Button::new(t.google).width(width)).clicked() {
                with_google = true;
            }
            ui.space(4.0);
            ui.horizontal(|ui| {
                let half = (ui.available_width() - 10.0) / 2.0;
                if ui.add(Button::new(t.cancel).width(half)).clicked() {
                    v.open = false;
                }
                let hosts = kind != Provider::Unknown || !v.imap.trim().is_empty();
                let ready = !v.busy && kind != Provider::Unsupported && !v.password.is_empty() && hosts;
                ui.add_enabled(ready, |ui| submit = ui.add(primary(t.verify).width(half)).clicked());
            });
        });
        v.open &= open;
        if !v.open {
            v.password = Zeroizing::default();
        }
        if submit {
            v.busy = true;
            v.error = None;
            // Google mostra la password per app a gruppi separati da spazi.
            let password = Zeroizing::new(v.password.split_whitespace().collect::<String>());
            let imap = v.imap.trim().to_string();
            let smtp = if v.smtp.trim().is_empty() { imap.clone() } else { v.smtp.trim().to_string() };
            let hosts = (!imap.is_empty()).then_some(Hosts { imap, smtp, smtp_port: 465 });
            let (email, remember) = (v.email.trim().to_lowercase(), v.remember);
            self.send(Command::VerifyMailbox { email, password, hosts, remember });
        }
        if with_google {
            self.verify.busy = true;
            self.send(Command::VerifyGoogle);
        }
    }

    fn compose_modal(&mut self, ctx: &mut Context, acts: &mut Vec<Act>) {
        let t = self.t();
        let case = self.snap.cases.iter().find(|c| c.case.id == self.compose.case);
        let site = case.map(|c| c.case.site_key.clone());
        let c = &mut self.compose;
        let mut open = c.open;
        let lines = if ctx.screen.height() < 700.0 { 10 } else { 15 };
        let (mut send, mut save, mut language, mut declared) = (false, false, false, false);
        modal(ctx, Id::new("compose"), &mut open, 640.0, |ui| {
            ui.spacing = 8.0;
            ui.horizontal(|ui| {
                let width = ui.available_width() - 180.0;
                ui.vertical(width, |ui| ui.subheading(t.mail_title));
                language = ui.add(Segmented::new(&mut c.language, &["Italiano", "English"]).fit()).changed();
            });
            let width = ui.available_width();
            ui.add(TextEdit::new(&mut c.draft.to).hint(t.mail_to).icon(Icon::Mail).width(width));
            if c.draft.to.trim().is_empty() {
                ui.horizontal(|ui| {
                    let width = ui.available_width() - 120.0;
                    ui.vertical(width, |ui| ui.caption(t.mail_no_to));
                    if let Some(site) = &site
                        && ui.add(quiet(t.open_site)).clicked()
                    {
                        acts.push(Act::Open(format!("https://{site}/")));
                    }
                });
            }
            ui.add(TextEdit::new(&mut c.draft.subject).hint(t.mail_subject).width(width));
            ui.add(TextEdit::new(&mut c.draft.body).rows(lines).width(width));
            if c.failed {
                ui.strong(t.sent_no);
            }
            let ready = c.draft.to.contains('@') && !c.busy;
            ui.horizontal(|ui| {
                ui.add_enabled(ready, |ui| {
                    if ui.add(quiet(t.open_mail)).clicked() {
                        match c.draft.mailto() {
                            Some(link) => acts.push(Act::Open(link)),
                            None => acts.push(Act::Toast(Icon::Info, t.too_long.into())),
                        }
                    }
                });
                if ui.add(quiet(t.copy)).clicked() {
                    ui.ctx.copy_text(format!("{}\n\n{}", c.draft.subject, c.draft.body));
                    acts.push(Act::Toast(Icon::Copy, t.copied.into()));
                }
                ui.add_enabled(ready, |ui| {
                    save = ui.add(quiet(t.save_eml)).clicked();
                    declared = ui.add(quiet(t.i_sent)).clicked();
                });
            });
            ui.horizontal(|ui| {
                let half = (ui.available_width() - 10.0) / 2.0;
                if ui.add(Button::new(t.cancel).width(half)).clicked() {
                    c.open = false;
                }
                let label = match &c.from {
                    _ if c.busy => t.sending.to_string(),
                    Some(from) if from.len() <= 26 => format!("{} {from}", t.send_from),
                    Some(_) => t.send.to_string(),
                    None => t.open_mail.to_string(),
                };
                ui.add_enabled(ready, |ui| send = ui.add(primary(&label).width(half)).clicked());
            });
        });
        c.open &= open;
        let english = c.language == 1;
        let id = c.case;
        if language {
            self.send(Command::PrepareDraft { case: id, english });
            return;
        }
        if declared {
            c.open = false;
            let address = c.draft.to.trim().to_string();
            self.send(Command::DeclareSent { case: id, address });
            self.page = CASES;
            return;
        }
        if send && c.from.is_some() {
            c.busy = true;
            c.failed = false;
            let draft = c.draft.clone();
            self.send(Command::SendDraft { case: id, draft, english });
        } else if send {
            match c.draft.mailto() {
                Some(link) => acts.push(Act::Open(link)),
                None => acts.push(Act::Toast(Icon::Info, t.too_long.into())),
            }
        }
        if save {
            let from = self.compose.from.clone().or_else(|| {
                self.snap.identities.iter().find(|i| i.verified_at.is_some()).map(|i| i.value.clone())
            });
            match self.compose.draft.eml(from.as_deref().unwrap_or_default()) {
                Ok(data) => self.dialog(ctx, move || {
                    let file =
                        rfd::FileDialog::new().add_filter("Email", &["eml"]).set_file_name("richiesta.eml");
                    file.save_file().map(|p| Picked::Eml(p, data))
                }),
                Err(_) => ctx.toast(Some(Icon::Warning), t.n_failed),
            }
        }
    }

    fn settings_modal(&mut self, ctx: &mut Context, acts: &mut Vec<Act>) {
        let t = self.t();
        let s = self.snap.clone();
        let mut open = self.settings_open;
        let (mut close, mut export, mut wipe) = (false, false, false);
        let key = &mut self.hibp_key;
        modal(ctx, Id::new("settings"), &mut open, 520.0, |ui| {
            ui.subheading(t.settings);
            ui.horizontal(|ui| {
                let width = ui.available_width() - 200.0;
                ui.vertical(width, |ui| ui.label(t.language));
                let mut language = usize::from(s.english);
                if ui.add(Segmented::new(&mut language, &["Italiano", "English"]).width(190.0)).changed() {
                    acts.push(Act::Send(Command::SetEnglish(language == 1)));
                }
            });
            ui.separator();
            let mut e = s.enabled;
            SettingsRow::new(t.sensitive).show(ui, |ui| {
                if ui.add(Toggle::new(&mut e.sensitive)).changed() {
                    acts.push(Act::Send(Command::SetEnabled(e)));
                }
            });
            ui.caption(t.sensitive_d);
            ui.separator();
            if !s.mailboxes.is_empty() {
                ui.caption(t.mailboxes);
                for m in s.mailboxes.iter().take(6) {
                    SettingsRow::new(m).show(ui, |ui| {
                        if ui.add(quiet(t.disconnect)).clicked() {
                            acts.push(Act::Send(Command::ForgetMailbox(m.clone())));
                        }
                    });
                }
                ui.separator();
            }
            SettingsRow::new(t.hibp_key).show(ui, |ui| {
                if s.hibp_key {
                    ui.secondary(t.saved);
                    if ui.add(quiet(t.remove)).clicked() {
                        acts.push(Act::Send(Command::SetHibpKey(None)));
                    }
                } else if ui.add(quiet(t.get_key)).clicked() {
                    acts.push(Act::Open("https://haveibeenpwned.com/API/Key".into()));
                }
            });
            if !s.hibp_key {
                ui.horizontal(|ui| {
                    let width = ui.available_width() - 110.0;
                    ui.add(TextEdit::new(key).hint(t.hibp_key).password().width(width));
                    if ui.add(Button::new(t.save).width(100.0)).clicked() && !key.trim().is_empty() {
                        acts.push(Act::Send(Command::SetHibpKey(Some(std::mem::take(key)))));
                    }
                });
            }
            ui.separator();
            ui.horizontal(|ui| {
                export = ui.add(Button::new(t.export).icon(Icon::Share).small()).clicked();
                wipe = ui.add(danger(t.wipe).icon(Icon::Trash).small()).clicked();
            });
            ui.space(4.0);
            ui.caption(&format!("Prospicio {} · {}", prospicio_core::VERSION, t.credits));
            let width = ui.available_width();
            close = ui.add(primary(t.close).width(width)).clicked();
        });
        self.settings_open = open && !close && !wipe;
        if export {
            self.dialog(ctx, || {
                let file =
                    rfd::FileDialog::new().add_filter("Markdown", &["md"]).set_file_name("pratiche.md");
                file.save_file().map(Picked::Export)
            });
        }
        if wipe {
            self.ask(Confirm {
                title: t.wipe_title.into(),
                body: t.wipe_d.into(),
                button: t.wipe,
                destructive: true,
                acts: vec![Act::Send(Command::WipeAll)],
                search_warning: false,
            });
        }
    }

    fn confirm_modal(&mut self, ctx: &mut Context, acts: &mut Vec<Act>) {
        let t = self.t();
        let (mut yes, mut no) = (false, false);
        if let Some(c) = &self.confirm {
            modal(ctx, Id::new("confirm"), &mut self.confirm_open, 460.0, |ui| {
                ui.subheading(&c.title);
                ui.label(&c.body);
                ui.space(8.0);
                ui.horizontal(|ui| {
                    let half = (ui.available_width() - 10.0) / 2.0;
                    no = ui.add(Button::new(t.cancel).width(half)).clicked();
                    let button = if c.destructive { danger(c.button) } else { primary(c.button) };
                    yes = ui.add(button.width(half)).clicked();
                });
            });
        }
        if yes && let Some(c) = &mut self.confirm {
            self.search_warned |= c.search_warning;
            acts.append(&mut c.acts);
        }
        self.confirm_open &= !(yes || no);
    }

    fn csv_modal(&mut self, ctx: &mut Context, acts: &mut Vec<Act>) {
        let t = self.t();
        let (sites, others) = self.csv;
        let (mut delete, mut keep) = (false, false);
        modal(ctx, Id::new("csv"), &mut self.csv_open, 460.0, |ui| {
            ui.subheading(t.csv_title);
            ui.label(&format!("{sites} {}", t.csv_found));
            if others > 0 {
                ui.secondary(&format!("{others} {}", t.csv_others));
            }
            ui.space(4.0);
            ui.label(t.csv_warn);
            ui.space(8.0);
            ui.horizontal(|ui| {
                let half = (ui.available_width() - 10.0) / 2.0;
                keep = ui.add(Button::new(t.keep).width(half)).clicked();
                delete = ui.add(danger(t.csv_delete).width(half)).clicked();
            });
        });
        if delete {
            acts.push(Act::Send(Command::DeleteImportedCsv));
        }
        if delete || keep {
            self.csv_open = false;
            self.page = ACCOUNTS;
            self.view.segment = accounts::MINE;
        }
    }
}

impl App for Prospicio {
    fn setup(&mut self, ctx: &mut Context) {
        self.logo = Some(ctx.add_image(64, 64, ICON_RGBA.to_vec()));
        if let Some(start) = self.starter.take() {
            self.engine = Some(start(ctx.waker()));
        }
    }

    fn file_dropped(&mut self, _ctx: &mut Context, path: &Path) {
        if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("csv")) {
            self.send(Command::ImportCsv(path.to_path_buf()));
        }
    }

    fn update(&mut self, ctx: &mut Context, _info: &FrameInfo) {
        self.poll(ctx);
        let time = f64::from(ctx.time as f32);
        if !self.pinned && time - self.prefs_at > 2.0 {
            self.prefs = preferences();
            self.prefs_at = time;
        }
        let dark = self.prefs.dark;
        theme::apply(ctx, dark);
        ctx.theme.reduce_motion = self.prefs.reduce_motion;
        ctx.theme.reduce_transparency = self.prefs.reduce_transparency;
        ctx.theme.increase_contrast = self.prefs.increase_contrast;
        theme::wallpaper(ctx, dark);

        let ink = Ink::new(dark);
        let screen = ctx.screen;
        let side = rect(14.0, 14.0, 236.0, screen.height() - 28.0);
        let main = Rect { min: vec2(side.max.x + 8.0, 0.0), max: screen.max };
        let column = (main.width() - 64.0).clamp(420.0, 760.0);
        let snap = self.snap.clone();
        let t = self.t();
        let mut acts = Vec::new();
        let page = self.page;

        if page == ACCOUNTS {
            self.rows.update(&snap, self.view.segment, &self.view.filter);
            let area = Rect::from_center_size(main.center(), vec2(column, main.height()));
            let area = Rect { min: vec2(area.min.x, 36.0), max: area.max };
            region(ctx, "page-accounts", area, |ui| {
                let mut p = Page { s: &snap, t, ink: &ink, view: &mut self.view, acts: &mut acts };
                accounts::header(ui, &mut p);
                ui.space(4.0);
                accounts::list(ui, p, &self.rows);
            });
        } else {
            region(ctx, "page", main, |ui| {
                let area = ScrollArea::new().id(PAGE_KEYS[page]).insets(36.0, 120.0);
                area.content_width(column).fade(18.0, 90.0).show(ui, |ui| {
                    let p = Page { s: &snap, t, ink: &ink, view: &mut self.view, acts: &mut acts };
                    match page {
                        SEARCH => pages::search::show(ui, p),
                        2 => pages::breaches::show(ui, p),
                        3 => pages::web::show(ui, p),
                        _ => pages::cases::show(ui, p),
                    }
                });
            });
        }

        self.sidebar(ctx, side);
        self.bars(ctx, main);
        self.site_sheet(ctx, &mut acts);
        self.verify_modal(ctx, &mut acts);
        self.compose_modal(ctx, &mut acts);
        self.settings_modal(ctx, &mut acts);
        self.confirm_modal(ctx, &mut acts);
        self.csv_modal(ctx, &mut acts);
        for act in acts {
            self.handle(ctx, act);
        }
        if self.page != page {
            ctx.request_relayout();
        }
    }
}
