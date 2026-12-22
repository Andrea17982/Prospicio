//! Schermate con dati finti: `PROSPICIO_CAPTURE=<cartella>`. Non apre l'archivio e non usa la rete.

use std::path::Path;
use std::sync::Arc;

use prospicio_core::dates::{DAY, now};
use prospicio_core::engine::{
    BreachRow, CaseRow, Certainty, NewsletterRow, Primary, Reason, SiteRow, Snapshot, Summary, Way,
};
use prospicio_core::identity::{Identity, Kind};
use prospicio_core::removal::cases::{Action, Case, CaseData, CaseKind, State};
use prospicio_core::removal::catalog::{Difficulty, Entry};
use prospicio_core::removal::contact::{Health, Plan};
use prospicio_core::removal::templates::{Facts, draft};
use prospicio_core::sources::Source;
use prospicio_core::sources::breaches::Breach;
use prospicio_core::sources::dossier::{Dossier, Field, Leak, Profile, Public};
use prospicio_core::store::{Newsletter, Ownership};
use rust_glass::headless::Headless;
use rust_glass::prelude::*;

use crate::app::{Compose, PAGE_KEYS, Prospicio, Verify};
use crate::pages::accounts;

const EMAIL: &str = "maria.rossi@esempio.it";
const SECOND: &str = "liutaia@lettere.example";

fn site(
    name: &str,
    ownership: Ownership,
    certainty: Certainty,
    sources: &[Source],
    primary: Primary,
) -> SiteRow {
    let key = format!("{}.example", name.to_lowercase().replace(' ', "-"));
    let reasons = sources
        .iter()
        .map(|s| Reason {
            source: *s,
            identity: Some(if *s == Source::Username { "mariarossi_" } else { EMAIL }.into()),
            url: (*s == Source::Username).then(|| format!("https://{key}/mariarossi_")),
        })
        .collect();
    let entry = Entry {
        name: name.into(),
        url: format!("https://{key}/account"),
        url_it: None,
        difficulty: if primary == Primary::Request { Difficulty::Hard } else { Difficulty::Easy },
        notes: Some("Vai in Impostazioni, scegli Privacy e premi Elimina account.".into()),
        notes_it: Some("Vai in Impostazioni, scegli Privacy e premi Elimina account.".into()),
        email: Some(format!("privacy@{key}")),
        domains: vec![key.clone()],
    };
    SiteRow {
        name: name.into(),
        reasons,
        certainty,
        ownership,
        sensitive: false,
        entry: Some(Arc::new(entry)),
        deleted: primary == Primary::Nothing,
        primary,
        key,
    }
}

fn case(id: i64, name: &str, kind: CaseKind, steps: &[(Action, i64)], recheckable: bool) -> CaseRow {
    let key = format!("{}.example", name.to_lowercase().replace(' ', "-"));
    let mut case = Case::new(key, kind, CaseData::default());
    case.id = id;
    let mut events = vec![(now() - 40 * DAY, State::Todo)];
    for (action, days) in steps {
        let at = now() - days * DAY;
        case.apply(*action, at);
        events.push((at, case.state));
    }
    case.tick(now());
    CaseRow { case, name: name.into(), entry: None, recheckable, unsent: vec![], events }
}

pub fn snapshot() -> Snapshot {
    use Certainty::{Certain, Likely, ToCheck};
    use Ownership::{Mine, Unknown};
    use Source::{Breach as Leak, Email, Mailbox, Passwords, Username};
    let identity = |id, kind, value: &str, verified: bool| Identity {
        id,
        kind,
        value: value.into(),
        verified_at: verified.then_some(1),
    };
    let news = |name: &str, messages, way, receipt, left: bool| NewsletterRow {
        item: Newsletter {
            host: format!("news.{}.example", name.to_lowercase().replace(' ', "-")),
            name: name.into(),
            links: None,
            messages,
            last_seen: now(),
            receipt,
            left_at: left.then(now),
        },
        way,
    };
    let leak = |title: &str, date: &str, classes: &[&str]| BreachRow {
        breach: Breach {
            name: title.into(),
            title: title.into(),
            domain: String::new(),
            date: date.into(),
            classes: classes.iter().map(|c| c.to_string()).collect(),
            sensitive: false,
        },
        emails: vec![EMAIL.into()],
        site_key: Some("bottega-musicale.example".into()),
    };
    Snapshot {
        identities: vec![
            identity(1, Kind::Email, EMAIL, true),
            identity(2, Kind::Email, "m.rossi@posta.example", false),
            identity(3, Kind::Username, "mariarossi_", false),
            identity(4, Kind::Name, "Maria Rossi", false),
            identity(5, Kind::City, "Bari", false),
            identity(6, Kind::Email, SECOND, true),
            identity(7, Kind::Phone, "+393330000000", false),
            identity(8, Kind::Username, "liutaia.bari", false),
            identity(9, Kind::Nickname, "Mari", false),
        ],
        verified: true,
        mailboxes: vec![EMAIL.into(), SECOND.into()],
        hibp_key: true,
        sites: vec![
            site("Forum del Vento", Unknown, ToCheck, &[Username], Primary::AskOwner),
            site("Fotogramma", Unknown, ToCheck, &[Username], Primary::AskOwner),
            site("Pixel Arena", Unknown, ToCheck, &[Username], Primary::AskOwner),
            site("Ricette Lente", Unknown, ToCheck, &[Username], Primary::AskOwner),
            site("Bottega Musicale", Mine, Certain, &[Passwords, Leak], Primary::Delete),
            site("Treni e Viaggi", Mine, Certain, &[Mailbox], Primary::Request),
            site("Lista Nozze", Mine, Certain, &[Passwords, Mailbox], Primary::Delete),
            site("Corsi Aperti", Mine, Likely, &[Email], Primary::Follow(2)),
            site("Vecchio Blog", Mine, Certain, &[Passwords, Username], Primary::Delete),
            site("Album Condiviso", Mine, Certain, &[Mailbox], Primary::Request),
            site("Mappe Libere", Mine, Certain, &[Username], Primary::Nothing),
        ],
        breaches: vec![
            leak("Bottega Musicale", "2024-03-11", &["Email addresses", "Passwords", "Names"]),
            leak("Quiz Lampo", "2021-07-02", &["Email addresses", "Usernames", "IP addresses"]),
        ],
        newsletters: vec![
            news("Bottega Musicale", 214, Way::OneClick, false, false),
            news("Offerte del Giorno", 167, Way::OneClick, false, false),
            news("Treni e Viaggi", 58, Way::Mail, true, false),
            news("Corsi Aperti", 41, Way::Page, false, false),
            news("Ricette Lente", 23, Way::OneClick, false, true),
        ],
        cases: vec![
            case(1, "Bottega Musicale", CaseKind::Delete, &[(Action::Start, 1)], false),
            case(2, "Corsi Aperti", CaseKind::Delete, &[(Action::MarkSent, 9)], false),
            case(3, "Quiz Lampo", CaseKind::Access, &[(Action::MarkSent, 36)], false),
            case(4, "Vecchio Blog", CaseKind::Delete, &[(Action::Start, 5), (Action::SaysDone, 2)], true),
            case(
                5,
                "Mappe Libere",
                CaseKind::Delete,
                &[(Action::Start, 20), (Action::SaysDone, 12), (Action::CheckGone, 12)],
                true,
            ),
        ],
        summary: Some(Summary { checked: 612, silent: 187, at: now(), complete: true }),
        ..Snapshot::default()
    }
}

fn write_bmp(path: &Path, w: u32, h: u32, rgba: &[u8]) -> Result<(), String> {
    let data = (w * h * 4) as usize;
    let mut out = Vec::with_capacity(54 + data);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(54 + data as u32).to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(-(h as i32)).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&[0; 24]);
    for px in rgba.as_chunks::<4>().0.iter().take(data / 4) {
        out.extend_from_slice(&[px[2], px[1], px[0], 255]);
    }
    std::fs::write(path, out).map_err(|e| format!("{}: {e}", path.display()))
}

/// Scheda di esempio: valori letti da profili finti e violazioni inventate.
fn dossier() -> Dossier {
    let public = |field, value: &str, site, year: Option<&str>| Public {
        field,
        value: value.into(),
        site,
        url: "https://profilo.example/".into(),
        year: year.map(String::from),
    };
    let leak = |field, title: &str, year: &str| Leak { field, title: title.into(), year: year.into() };
    let profile = |site, proven| Profile {
        site,
        username: "mariarossi_".into(),
        url: format!("https://{}.example/mariarossi_", site),
        proven,
    };
    Dossier {
        public: vec![
            public(Field::Name, "Maria Rossi", "GitHub", Some("2024")),
            public(Field::City, "Lecce", "Gravatar", None),
            public(Field::Work, "Liutaia, Bottega Musicale", "Gravatar", None),
        ],
        leaks: vec![
            leak(Field::Phone, "Bottega Musicale", "2024"),
            leak(Field::Phone, "Quiz Lampo", "2021"),
            leak(Field::Birth, "Quiz Lampo", "2021"),
            leak(Field::Address, "Bottega Musicale", "2024"),
        ],
        profiles: vec![profile("Mastodon", false), profile("Lichess", false), profile("GitHub", true)],
        leaks_known: true,
        silent: vec![],
        code: "prospicio-1a2b3c4d".into(),
    }
}

type Scene = (&'static str, fn(&mut Prospicio));

/// Esporta le due versioni del README dalla stessa scena, senza dati reali.
fn capture_accounts(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    for english in [false, true] {
        for dark in [false, true] {
            let mut head = Headless::new(1120, 760, 1.0)?;
            let mut app = Prospicio::new(1, None);
            app.pinned = true;
            app.prefs.dark = dark;
            let mut sample = Snapshot { english, ..snapshot() };
            if english {
                for site in &mut sample.sites {
                    site.name = match site.name.as_str() {
                        "Bottega Musicale" => "Music Shop",
                        "Treni e Viaggi" => "Rail Travel",
                        "Lista Nozze" => "Wedding Registry",
                        "Corsi Aperti" => "Open Courses",
                        "Vecchio Blog" => "Old Blog",
                        "Album Condiviso" => "Shared Album",
                        _ => continue,
                    }
                    .into();
                }
            }
            app.snap = Arc::new(sample);
            app.view.segment = accounts::MINE;
            app.setup(&mut head.ctx);
            head.settle(&mut app, 3.0);
            let name = if english { "accounts" } else { "account" };
            let theme = match (dark, english) {
                (false, _) => "",
                (true, true) => "-dark",
                (true, false) => "-scuro",
            };
            write_bmp(&dir.join(format!("{name}{theme}.bmp")), 1120, 760, &head.pixels())?;
        }
    }
    Ok(())
}

pub fn capture(dir: &Path) -> Result<(), String> {
    if std::env::var_os("PROSPICIO_README").is_some() {
        return capture_accounts(dir);
    }
    let scenes: [Scene; 11] = [
        ("gruppi", |a| {
            let s = Arc::make_mut(&mut a.snap);
            s.groups.closed = vec![Kind::Email, Kind::Username, Kind::Name];
            s.groups.hidden = vec![Kind::Phone];
        }),
        ("newsletter", |a| {
            a.page = 1;
            a.view.segment = accounts::NEWS;
        }),
        ("site", |a| {
            a.page = 1;
            a.site = Some("bottega-musicale.example".into());
            a.site_open = true;
        }),
        ("trying", |a| {
            a.page = 1;
            a.trying = Some("bottega-musicale.example".into());
        }),
        ("guasto", |a| {
            a.page = 4;
            let key = "bottega-musicale.example";
            let policy = Some(format!("https://{key}/privacy"));
            let plan = Plan { contact: None, health: Health::Broken(1014), policy, relay: false };
            a.plans.insert(key.into(), plan);
            a.site = Some(key.into());
            a.site_open = true;
        }),
        ("newsletter-altri", |a| {
            a.page = 4;
            let key = "ricette-lente.example";
            let plan = Plan { contact: None, health: Health::Unknown, policy: None, relay: true };
            a.plans.insert(key.into(), plan);
            a.site = Some(key.into());
            a.site_open = true;
        }),
        ("compose", |a| {
            a.page = 4;
            let ids = [EMAIL.to_string(), SECOND.to_string(), "m.rossi@posta.example".to_string()];
            let facts = Facts {
                site: "Treni e Viaggi",
                identifiers: &ids,
                name: "Maria Rossi",
                page: None,
                reminder_of: None,
                english: false,
            };
            let draft = draft(CaseKind::Delete, &facts, "privacy@treni-e-viaggi.example");
            let (from, missing) = (ids[..2].to_vec(), ids[2..].to_vec());
            a.compose = Compose { open: true, case: 2, draft, from, missing, ..Compose::default() };
        }),
        ("verify", |a| {
            a.verify =
                Verify { open: true, email: "maria@gmail.com".into(), remember: true, ..Verify::default() };
        }),
        ("settings", |a| a.settings_open = true),
        ("scheda-vuota", |a| {
            a.page = 3;
            a.view.dossier = None;
            a.view.form = crate::pages::dossier::Form::default();
            a.snap = Arc::default();
        }),
        ("empty", |a| a.snap = Arc::default()),
    ];
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    for (w, h) in [(1120u32, 760u32), (860, 600), (2560, 1400)] {
        for dark in [false, true] {
            let mut head = Headless::new(w, h, 1.0)?;
            let fresh = |page: usize| {
                let mut app = Prospicio::new(page, None);
                app.pinned = true;
                app.prefs = crate::platform::Preferences { dark, ..Default::default() };
                app.snap = Arc::new(snapshot());
                app.view.form.sync(&app.snap.identities);
                app.view.form.fill(&dossier());
                app.view.dossier = Some(Arc::new(dossier()));
                app
            };
            let mode = if dark { "scuro" } else { "chiaro" };
            let mut shot = |mut app: Prospicio, name: &str| {
                app.setup(&mut head.ctx);
                head.settle(&mut app, 3.0);
                write_bmp(&dir.join(format!("{name}-{mode}-{w}.bmp")), w, h, &head.pixels())?;
                // Chiude le finestre sovrapposte prima della scena successiva.
                (app.site_open, app.settings_open) = (false, false);
                (app.compose.open, app.verify.open) = (false, false);
                app.trying = None;
                head.settle(&mut app, 3.0);
                Ok::<(), String>(())
            };
            for (page, key) in PAGE_KEYS.iter().enumerate() {
                let mut app = fresh(page);
                app.view.segment = if page == 1 { accounts::MINE } else { 0 };
                shot(app, key)?;
            }
            for (name, prepare) in &scenes {
                let mut app = fresh(0);
                prepare(&mut app);
                shot(app, name)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use prospicio_core::engine::{Config, start};
    use prospicio_core::net::Net;
    use prospicio_core::vault::MemoryVault;
    use rust_glass::input::{Event, Key};

    use super::*;

    fn head() -> Option<Headless> {
        let head = Headless::new(1120, 760, 1.0);
        if head.is_err() {
            eprintln!("nessuna GPU: prova dell'interfaccia saltata");
        }
        head.ok()
    }

    fn click(head: &mut Headless, app: &mut Prospicio, x: f32, y: f32) {
        for event in [Event::PointerMoved(vec2(x, y)), Event::PointerDown, Event::PointerUp] {
            head.step(app, 1.0 / 60.0, &[event]);
        }
        head.settle(app, 2.0);
    }

    fn wait(head: &mut Headless, app: &mut Prospicio, ready: impl Fn(&Prospicio) -> bool) {
        let end = Instant::now() + Duration::from_secs(10);
        while !ready(app) {
            assert!(
                Instant::now() < end,
                "nessuna risposta dal motore: {} dati, campo «{}»",
                app.snap.identities.len(),
                app.view.input
            );
            std::thread::sleep(Duration::from_millis(10));
            head.step(app, 1.0 / 60.0, &[]);
        }
        head.settle(app, 2.0);
    }

    #[test]
    fn typing_adds_data_and_search_asks_for_verification() {
        let Some(mut head) = head() else { return };
        let dir = std::env::temp_dir().join(format!("prospicio-ui-{}", std::process::id()));
        let config = Config {
            dir: dir.clone(),
            vault: Arc::new(MemoryVault::default()),
            net: Net::loopback().unwrap(),
            user_sites: vec![],
            email_sites: vec![],
            google: None,
            wake: Arc::new(|| {}),
        };
        let mut app = Prospicio::new(0, Some(Box::new(move |_| start(config))));
        app.pinned = true;
        app.setup(&mut head.ctx);
        head.settle(&mut app, 2.0);

        click(&mut head, &mut app, 540.0, 153.0);
        let text = "maria@esempio.it, mariarossi_, Maria Rossi, luca@esempio.it";
        head.step(&mut app, 1.0 / 60.0, &[Event::Text(text.into())]);
        click(&mut head, &mut app, 996.0, 153.0);
        wait(&mut head, &mut app, |a| a.snap.identities.len() == 4);
        assert!(app.view.input.is_empty());

        // Invio funziona come il pulsante.
        click(&mut head, &mut app, 540.0, 153.0);
        head.step(&mut app, 1.0 / 60.0, &[Event::Text("secondo_nick".into())]);
        head.step(&mut app, 1.0 / 60.0, &[Event::Key(Key::Enter)]);
        wait(&mut head, &mut app, |a| a.snap.identities.len() == 5);

        // Senza un'email verificata Cerca apre la verifica e non parte nulla.
        click(&mut head, &mut app, 898.0, 707.0);
        assert!(app.verify.open);
        assert_eq!(app.verify.email, "maria@esempio.it");
        assert!(!app.progress.running);
        drop(app);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_form_saves_what_is_typed_and_asks_to_verify() {
        let Some(mut head) = head() else { return };
        let dir = std::env::temp_dir().join(format!("prospicio-scheda-{}", std::process::id()));
        let config = Config {
            dir: dir.clone(),
            vault: Arc::new(MemoryVault::default()),
            net: Net::loopback().unwrap(),
            user_sites: vec![],
            email_sites: vec![],
            google: None,
            wake: Arc::new(|| {}),
        };
        let mut app = Prospicio::new(3, Some(Box::new(move |_| start(config))));
        app.pinned = true;
        app.setup(&mut head.ctx);
        head.settle(&mut app, 2.0);

        // Senza email non parte nulla.
        click(&mut head, &mut app, 500.0, 271.0);
        head.step(&mut app, 1.0 / 60.0, &[Event::Text("maria".into())]);
        click(&mut head, &mut app, 436.0, 632.0);
        assert!(!app.verify.open && !app.view.rebuilding);

        click(&mut head, &mut app, 870.0, 175.0);
        head.step(&mut app, 1.0 / 60.0, &[Event::Text("Maria@esempio.it".into())]);
        click(&mut head, &mut app, 436.0, 632.0);
        assert!(app.verify.open && app.verify.then_rebuild && !app.view.rebuilding);
        assert_eq!(app.verify.email, "maria@esempio.it");
        wait(&mut head, &mut app, |a| a.snap.identities.len() == 2);
        drop(app);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn groups_close_hide_and_come_back_with_new_data() {
        let Some(mut head) = head() else { return };
        let dir = std::env::temp_dir().join(format!("prospicio-gruppi-{}", std::process::id()));
        let config = Config {
            dir: dir.clone(),
            vault: Arc::new(MemoryVault::default()),
            net: Net::loopback().unwrap(),
            user_sites: vec![],
            email_sites: vec![],
            google: None,
            wake: Arc::new(|| {}),
        };
        let mut app = Prospicio::new(0, Some(Box::new(move |_| start(config))));
        app.pinned = true;
        app.setup(&mut head.ctx);
        head.settle(&mut app, 2.0);
        let add = |head: &mut Headless, app: &mut Prospicio, text: &str| {
            click(head, app, 540.0, 153.0);
            head.step(app, 1.0 / 60.0, &[Event::Text(text.into())]);
            head.step(app, 1.0 / 60.0, &[Event::Key(Key::Enter)]);
        };
        add(&mut head, &mut app, "maria@esempio.it, mariarossi_");
        wait(&mut head, &mut app, |a| a.snap.identities.len() == 2);

        // Il titolo chiude e riapre il gruppo.
        click(&mut head, &mut app, 600.0, 302.0);
        wait(&mut head, &mut app, |a| a.snap.groups.closed == [Kind::Email]);
        click(&mut head, &mut app, 600.0, 302.0);
        wait(&mut head, &mut app, |a| a.snap.groups.closed.is_empty());

        // Dal menu si nasconde, e un nuovo dato dello stesso tipo lo fa ricomparire.
        click(&mut head, &mut app, 1029.0, 255.0);
        click(&mut head, &mut app, 900.0, 281.0);
        wait(&mut head, &mut app, |a| a.snap.groups.hidden == [Kind::Email]);
        head.step(&mut app, 1.0 / 60.0, &[Event::Key(Key::Escape)]);
        head.settle(&mut app, 2.0);
        add(&mut head, &mut app, "luca@esempio.it");
        wait(&mut head, &mut app, |a| a.snap.identities.len() == 3 && a.snap.groups.hidden.is_empty());
        drop(app);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rows_open_the_right_windows() {
        let Some(mut head) = head() else { return };
        let mut app = Prospicio::new(1, None);
        app.pinned = true;
        app.snap = Arc::new(snapshot());
        app.view.segment = accounts::MINE;
        app.setup(&mut head.ctx);
        head.settle(&mut app, 2.0);

        click(&mut head, &mut app, 1038.0, 270.0);
        assert_eq!(app.trying.as_deref(), Some("bottega-musicale.example"), "Elimina prova da solo");
        app.trying = None;
        head.settle(&mut app, 2.0);

        click(&mut head, &mut app, 987.0, 270.0);
        assert_eq!(app.view.selected.len(), 1);

        // Segui porta alla pratica del sito.
        click(&mut head, &mut app, 1042.0, 444.0);
        assert_eq!(app.page, 4);
        assert_eq!(app.view.history, Some(2));
    }

    #[test]
    fn long_lists_stay_within_a_frame() {
        let Some(mut head) = head() else { return };
        let mut app = Prospicio::new(1, None);
        app.pinned = true;
        let mut s = snapshot();
        let model = s.sites[4].clone();
        s.sites = (0..10_000)
            .map(|i| {
                let mut r = model.clone();
                r.key = format!("sito-{i}.example");
                r
            })
            .collect();
        app.snap = Arc::new(s);
        app.view.segment = accounts::MINE;
        app.setup(&mut head.ctx);
        head.settle(&mut app, 2.0);
        head.step(&mut app, 1.0 / 60.0, &[Event::PointerMoved(vec2(600.0, 400.0))]);
        let mut worst = 0f32;
        for _ in 0..60 {
            head.step(&mut app, 1.0 / 60.0, &[Event::Scroll(vec2(0.0, -400.0))]);
            worst = worst.max(head.info.ui_ms);
        }
        eprintln!("10.000 righe: al massimo {worst:.2} ms per fotogramma");
        assert!(worst < 100.0);
    }
}
