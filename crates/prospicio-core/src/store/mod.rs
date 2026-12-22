//! Archivio SQLite con i campi personali cifrati (XChaCha20-Poly1305).

use std::path::Path;

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rusqlite::{Connection, OptionalExtension, params};
use zeroize::Zeroizing;

use crate::identity::{Identity, Kind};
use crate::removal::cases::{Case, CaseData, CaseKind, ClosedBy, State};
use crate::sources::Source;
use crate::sources::breaches::Breach;
use crate::sources::mailbox::Unsubscribe;

const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 24;

const SCHEMA: &str = "
CREATE TABLE identity (
  id INTEGER PRIMARY KEY,
  kind TEXT NOT NULL,
  value_enc BLOB NOT NULL,
  verified_at INTEGER
);
CREATE TABLE finding (
  id INTEGER PRIMARY KEY,
  site_key TEXT NOT NULL,
  source TEXT NOT NULL,
  identity_id INTEGER REFERENCES identity(id) ON DELETE CASCADE,
  url_enc BLOB,
  item TEXT NOT NULL DEFAULT '',
  ownership TEXT NOT NULL DEFAULT 'unknown',
  sensitive INTEGER NOT NULL DEFAULT 0,
  first_seen INTEGER NOT NULL,
  last_seen INTEGER NOT NULL,
  UNIQUE (site_key, source, identity_id)
);
CREATE TABLE breach (
  identity_id INTEGER NOT NULL REFERENCES identity(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  data_enc BLOB NOT NULL,
  PRIMARY KEY (identity_id, name)
);
CREATE TABLE newsletter (
  host TEXT PRIMARY KEY,
  name_enc BLOB NOT NULL,
  links_enc BLOB,
  messages INTEGER NOT NULL,
  last_seen INTEGER NOT NULL,
  receipt INTEGER NOT NULL,
  left_at INTEGER
);
CREATE TABLE removal_case (
  id INTEGER PRIMARY KEY,
  site_key TEXT NOT NULL,
  kind TEXT NOT NULL,
  state TEXT NOT NULL,
  sent_at INTEGER,
  due_at INTEGER,
  closed_at INTEGER,
  closed_by TEXT,
  data_enc BLOB NOT NULL
);
CREATE TABLE case_event (
  id INTEGER PRIMARY KEY,
  case_id INTEGER NOT NULL REFERENCES removal_case(id) ON DELETE CASCADE,
  at INTEGER NOT NULL,
  what TEXT NOT NULL
);
CREATE TABLE scan_progress (
  identity_id INTEGER NOT NULL REFERENCES identity(id) ON DELETE CASCADE,
  source TEXT NOT NULL,
  item TEXT NOT NULL,
  answered INTEGER NOT NULL,
  PRIMARY KEY (identity_id, source, item)
) WITHOUT ROWID;
CREATE TABLE setting (key TEXT PRIMARY KEY, value_enc BLOB NOT NULL);
PRAGMA user_version = 1;
";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ownership {
    Unknown,
    Mine,
    NotMine,
}

impl Ownership {
    pub fn key(self) -> &'static str {
        match self {
            Ownership::Unknown => "unknown",
            Ownership::Mine => "mine",
            Ownership::NotMine => "not_mine",
        }
    }

    fn from_key(key: &str) -> Ownership {
        match key {
            "mine" => Ownership::Mine,
            "not_mine" => Ownership::NotMine,
            _ => Ownership::Unknown,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Finding {
    pub site_key: String,
    pub source: Source,
    pub identity_id: Option<i64>,
    pub url: Option<String>,
    /// Voce della lista da cui proviene, per poter ripetere il controllo.
    pub item: String,
    pub ownership: Ownership,
    pub sensitive: bool,
    pub first_seen: i64,
}

#[derive(Clone, Debug)]
pub struct Newsletter {
    pub host: String,
    pub name: String,
    pub links: Option<Unsubscribe>,
    pub messages: u32,
    pub last_seen: i64,
    pub receipt: bool,
    pub left_at: Option<i64>,
}

pub struct Store {
    db: Connection,
    cipher: XChaCha20Poly1305,
}

type Res<T> = rusqlite::Result<T>;

pub fn new_key() -> Zeroizing<Vec<u8>> {
    let mut key = Zeroizing::new(vec![0u8; KEY_LEN]);
    getrandom::fill(&mut key).expect("generatore casuale di sistema");
    key
}

fn enum_key<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_value(value).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default()
}

fn enum_from<T: serde::de::DeserializeOwned>(key: &str) -> Option<T> {
    serde_json::from_value(serde_json::Value::from(key)).ok()
}

impl Store {
    pub fn open(path: &Path, key: &[u8]) -> Result<Store, String> {
        let db = Connection::open(path).map_err(|e| e.to_string())?;
        Self::init(db, key)
    }

    pub fn in_memory(key: &[u8]) -> Result<Store, String> {
        Self::init(Connection::open_in_memory().map_err(|e| e.to_string())?, key)
    }

    fn init(db: Connection, key: &[u8]) -> Result<Store, String> {
        let cipher = XChaCha20Poly1305::new_from_slice(key).map_err(|_| "chiave non valida")?;
        let setup = || -> Res<()> {
            db.pragma_update(None, "journal_mode", "WAL")?;
            db.pragma_update(None, "foreign_keys", "ON")?;
            db.pragma_update(None, "secure_delete", "ON")?;
            let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
            if version == 0 {
                db.execute_batch(&format!("BEGIN;{SCHEMA}COMMIT;"))?;
            }
            Ok(())
        };
        setup().map_err(|e| e.to_string())?;
        Ok(Store { db, cipher })
    }

    /// Il nome del campo è autenticato: un valore non può essere spostato in un'altra colonna.
    fn seal(&self, field: &str, value: &str) -> Vec<u8> {
        let mut nonce = [0u8; NONCE_LEN];
        getrandom::fill(&mut nonce).expect("generatore casuale di sistema");
        let payload = Payload { msg: value.as_bytes(), aad: field.as_bytes() };
        let sealed = self.cipher.encrypt(&XNonce::from(nonce), payload).expect("cifratura in memoria");
        [nonce.as_slice(), &sealed].concat()
    }

    fn open_field(&self, field: &str, blob: &[u8]) -> Option<String> {
        let (nonce, sealed) = blob.split_at_checked(NONCE_LEN)?;
        let nonce: [u8; NONCE_LEN] = nonce.try_into().ok()?;
        let payload = Payload { msg: sealed, aad: field.as_bytes() };
        String::from_utf8(self.cipher.decrypt(&XNonce::from(nonce), payload).ok()?).ok()
    }

    /// Raggruppa più scritture in una sola transazione.
    pub fn batch(&self, work: impl FnOnce(&Store) -> Res<()>) -> Res<()> {
        let tx = self.db.unchecked_transaction()?;
        work(self)?;
        tx.commit()
    }

    pub fn identities(&self) -> Res<Vec<Identity>> {
        let mut q =
            self.db.prepare_cached("SELECT id, kind, value_enc, verified_at FROM identity ORDER BY id")?;
        let rows = q.query_map([], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Vec<u8>>(2)?, r.get(3)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, kind, blob, verified_at) = row?;
            if let (Some(kind), Some(value)) = (Kind::from_key(&kind), self.open_field("identity", &blob)) {
                out.push(Identity { id, kind, value, verified_at });
            }
        }
        Ok(out)
    }

    /// Aggiunge i dati nuovi e restituisce quanti erano già presenti.
    pub fn add_identities(&self, items: &[(Kind, String)]) -> Res<usize> {
        let mut known: std::collections::HashSet<(Kind, String)> =
            self.identities()?.into_iter().map(|i| (i.kind, i.value.to_lowercase())).collect();
        let mut duplicates = 0;
        self.batch(|s| {
            for (kind, value) in items {
                if !known.insert((*kind, value.to_lowercase())) {
                    duplicates += 1;
                    continue;
                }
                s.db.execute(
                    "INSERT INTO identity (kind, value_enc) VALUES (?1, ?2)",
                    params![kind.key(), s.seal("identity", value)],
                )?;
            }
            Ok(())
        })?;
        Ok(duplicates)
    }

    pub fn remove_identity(&self, id: i64) -> Res<()> {
        self.db.execute("DELETE FROM identity WHERE id = ?1", [id]).map(|_| ())
    }

    pub fn set_verified(&self, email: &str, at: i64) -> Res<()> {
        self.add_identities(&[(Kind::Email, email.to_string())])?;
        for i in self.identities()? {
            if i.kind == Kind::Email && i.value == email {
                self.db.execute("UPDATE identity SET verified_at = ?1 WHERE id = ?2", params![at, i.id])?;
            }
        }
        Ok(())
    }

    pub fn has_verified_email(&self) -> Res<bool> {
        self.db.query_row(
            "SELECT EXISTS (SELECT 1 FROM identity WHERE kind = 'email' AND verified_at IS NOT NULL)",
            [],
            |r| r.get(0),
        )
    }

    pub fn add_finding(&self, f: &Finding) -> Res<()> {
        // Un sito già attribuito mantiene la scelta fatta dalla persona.
        let chosen: Option<String> = self
            .db
            .query_row(
                "SELECT ownership FROM finding WHERE site_key = ?1 AND ownership <> 'unknown' LIMIT 1",
                [&f.site_key],
                |r| r.get(0),
            )
            .optional()?;
        let ownership = chosen.unwrap_or_else(|| f.ownership.key().to_string());
        let url = f.url.as_ref().map(|u| self.seal("finding", u));
        let updated = self.db.execute(
            "UPDATE finding SET last_seen = ?1, url_enc = ?2, item = ?3
             WHERE site_key = ?4 AND source = ?5 AND identity_id IS ?6",
            params![f.first_seen, url, f.item, f.site_key, f.source.key(), f.identity_id],
        )?;
        if updated == 0 {
            self.db.execute(
                "INSERT INTO finding
                 (site_key, source, identity_id, url_enc, item, ownership, sensitive, first_seen, last_seen)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
                params![
                    f.site_key,
                    f.source.key(),
                    f.identity_id,
                    url,
                    f.item,
                    ownership,
                    f.sensitive,
                    f.first_seen
                ],
            )?;
        }
        Ok(())
    }

    pub fn findings(&self) -> Res<Vec<Finding>> {
        let mut q = self.db.prepare_cached(
            "SELECT site_key, source, identity_id, url_enc, item, ownership, sensitive, first_seen
             FROM finding ORDER BY first_seen DESC, id",
        )?;
        let rows = q.query_map([], |r| {
            let source: String = r.get(1)?;
            let url: Option<Vec<u8>> = r.get(3)?;
            Ok(Finding {
                site_key: r.get(0)?,
                source: Source::from_key(&source).unwrap_or(Source::Manual),
                identity_id: r.get(2)?,
                url: url.and_then(|u| self.open_field("finding", &u)),
                item: r.get(4)?,
                ownership: Ownership::from_key(&r.get::<_, String>(5)?),
                sensitive: r.get(6)?,
                first_seen: r.get(7)?,
            })
        })?;
        rows.collect()
    }

    pub fn set_ownership(&self, site_key: &str, value: Ownership) -> Res<()> {
        self.db
            .execute("UPDATE finding SET ownership = ?1 WHERE site_key = ?2", params![value.key(), site_key])
            .map(|_| ())
    }

    pub fn save_breach(&self, identity_id: i64, breach: &Breach) -> Res<()> {
        self.db
            .execute(
                "INSERT OR REPLACE INTO breach (identity_id, name, data_enc) VALUES (?1, ?2, ?3)",
                params![identity_id, breach.name, self.seal("breach", &breach.to_saved())],
            )
            .map(|_| ())
    }

    pub fn breaches(&self) -> Res<Vec<(i64, Breach)>> {
        let mut q = self.db.prepare_cached("SELECT identity_id, data_enc FROM breach")?;
        let rows = q.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?)))?;
        let mut out = Vec::new();
        for row in rows {
            let (id, blob) = row?;
            if let Some(b) = self.open_field("breach", &blob).and_then(|t| Breach::from_saved(&t)) {
                out.push((id, b));
            }
        }
        out.sort_by(|a, b| b.1.date.cmp(&a.1.date));
        Ok(out)
    }

    pub fn save_newsletter(&self, n: &Newsletter) -> Res<()> {
        let links = n
            .links
            .as_ref()
            .map(|l| self.seal("newsletter", &serde_json::to_string(l).expect("testo serializzabile")));
        // Un messaggio arrivato dopo la richiesta riporta la newsletter tra quelle attive.
        self.db
            .execute(
                "INSERT INTO newsletter (host, name_enc, links_enc, messages, last_seen, receipt)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT (host) DO UPDATE SET name_enc = ?2, links_enc = ?3, messages = ?4,
                   last_seen = ?5, receipt = ?6,
                   left_at = CASE WHEN ?5 > left_at + 864000 THEN NULL ELSE left_at END",
                params![n.host, self.seal("sender", &n.name), links, n.messages, n.last_seen, n.receipt],
            )
            .map(|_| ())
    }

    pub fn newsletters(&self) -> Res<Vec<Newsletter>> {
        let mut q = self.db.prepare_cached(
            "SELECT host, name_enc, links_enc, messages, last_seen, receipt, left_at
             FROM newsletter ORDER BY messages DESC, host",
        )?;
        let rows = q.query_map([], |r| {
            let host: String = r.get(0)?;
            let links: Option<Vec<u8>> = r.get(2)?;
            Ok(Newsletter {
                name: self.open_field("sender", &r.get::<_, Vec<u8>>(1)?).unwrap_or_else(|| host.clone()),
                host,
                links: links
                    .and_then(|l| self.open_field("newsletter", &l))
                    .and_then(|l| serde_json::from_str(&l).ok()),
                messages: r.get(3)?,
                last_seen: r.get(4)?,
                receipt: r.get(5)?,
                left_at: r.get(6)?,
            })
        })?;
        rows.collect()
    }

    pub fn newsletter_left(&self, host: &str, at: i64) -> Res<()> {
        self.db.execute("UPDATE newsletter SET left_at = ?1 WHERE host = ?2", params![at, host]).map(|_| ())
    }

    pub fn save_case(&self, c: &mut Case) -> Res<()> {
        let data = self.seal("case", &serde_json::to_string(&c.data).expect("testo serializzabile"));
        let by = c.closed_by.map(|b| enum_key(&b));
        if c.id == 0 {
            self.db.execute(
                "INSERT INTO removal_case (site_key, kind, state, sent_at, due_at, closed_at, closed_by, data_enc)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    c.site_key,
                    enum_key(&c.kind),
                    enum_key(&c.state),
                    c.sent_at,
                    c.due_at,
                    c.closed_at,
                    by,
                    data
                ],
            )?;
            c.id = self.db.last_insert_rowid();
        } else {
            self.db.execute(
                "UPDATE removal_case SET state = ?1, sent_at = ?2, due_at = ?3, closed_at = ?4,
                 closed_by = ?5, data_enc = ?6 WHERE id = ?7",
                params![enum_key(&c.state), c.sent_at, c.due_at, c.closed_at, by, data, c.id],
            )?;
        }
        Ok(())
    }

    pub fn cases(&self) -> Res<Vec<Case>> {
        let mut q = self.db.prepare_cached(
            "SELECT id, site_key, kind, state, sent_at, due_at, closed_at, closed_by, data_enc
             FROM removal_case ORDER BY id DESC",
        )?;
        let rows = q.query_map([], |r| {
            let by: Option<String> = r.get(7)?;
            let data: Vec<u8> = r.get(8)?;
            Ok(Case {
                id: r.get(0)?,
                site_key: r.get(1)?,
                kind: enum_from(&r.get::<_, String>(2)?).unwrap_or(CaseKind::Delete),
                state: enum_from(&r.get::<_, String>(3)?).unwrap_or(State::Todo),
                sent_at: r.get(4)?,
                due_at: r.get(5)?,
                closed_at: r.get(6)?,
                closed_by: by.and_then(|b| enum_from::<ClosedBy>(&b)),
                data: self
                    .open_field("case", &data)
                    .and_then(|d| serde_json::from_str::<CaseData>(&d).ok())
                    .unwrap_or_default(),
            })
        })?;
        rows.collect()
    }

    pub fn delete_case(&self, id: i64) -> Res<()> {
        self.db.execute("DELETE FROM removal_case WHERE id = ?1", [id]).map(|_| ())
    }

    pub fn log_event(&self, case_id: i64, at: i64, state: State) -> Res<()> {
        self.db
            .execute(
                "INSERT INTO case_event (case_id, at, what) VALUES (?1, ?2, ?3)",
                params![case_id, at, enum_key(&state)],
            )
            .map(|_| ())
    }

    pub fn events(&self) -> Res<Vec<(i64, i64, State)>> {
        let mut q = self.db.prepare_cached("SELECT case_id, at, what FROM case_event ORDER BY id")?;
        let rows = q.query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, enum_from(&r.get::<_, String>(2)?).unwrap_or(State::Todo)))
        })?;
        rows.collect()
    }

    pub fn mark_checked(&self, identity_id: i64, source: Source, item: &str, answered: bool) -> Res<()> {
        self.db
            .execute(
                "INSERT OR REPLACE INTO scan_progress (identity_id, source, item, answered) VALUES (?1, ?2, ?3, ?4)",
                params![identity_id, source.key(), item, answered],
            )
            .map(|_| ())
    }

    pub fn checked(&self) -> Res<std::collections::HashSet<(i64, String, String)>> {
        let mut q = self.db.prepare_cached("SELECT identity_id, source, item FROM scan_progress")?;
        q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect()
    }

    /// Fonte, voce ed esito (ha risposto o no) di ogni controllo dell'ultima ricerca.
    pub fn progress_rows(&self) -> Res<Vec<(String, String, bool)>> {
        let mut q = self.db.prepare_cached("SELECT source, item, answered FROM scan_progress")?;
        q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect()
    }

    pub fn clear_progress(&self) -> Res<()> {
        self.db.execute("DELETE FROM scan_progress", []).map(|_| ())
    }

    pub fn setting(&self, key: &str) -> Option<String> {
        let blob: Vec<u8> = self
            .db
            .query_row("SELECT value_enc FROM setting WHERE key = ?1", [key], |r| r.get(0))
            .optional()
            .ok()??;
        self.open_field(key, &blob)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Res<()> {
        self.db
            .execute(
                "INSERT OR REPLACE INTO setting (key, value_enc) VALUES (?1, ?2)",
                params![key, self.seal(key, value)],
            )
            .map(|_| ())
    }

    pub fn remove_setting(&self, key: &str) -> Res<()> {
        self.db.execute("DELETE FROM setting WHERE key = ?1", [key]).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_personal_is_readable_on_disk() {
        let dir = std::env::temp_dir().join(format!("prospicio-store-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.db");
        let key = new_key();
        {
            let s = Store::open(&path, &key).unwrap();
            s.add_identities(&[(Kind::Email, "riconoscibile@esempio.it".into())]).unwrap();
            s.set_setting("nota", "riconoscibile").unwrap();
        }
        for f in std::fs::read_dir(&dir).unwrap().flatten() {
            let data = std::fs::read(f.path()).unwrap();
            assert!(memchr::memmem::find(&data, b"riconoscibile").is_none(), "{:?}", f.path());
        }
        let s = Store::open(&path, &key).unwrap();
        assert_eq!(s.identities().unwrap()[0].value, "riconoscibile@esempio.it");
        drop(s);
        let other = Store::open(&path, &new_key()).unwrap();
        assert!(other.identities().unwrap().is_empty(), "una chiave diversa non legge nulla");
        drop(other);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ownership_survives_new_scans() {
        let s = Store::in_memory(&new_key()).unwrap();
        s.add_identities(&[(Kind::Username, "a".into()), (Kind::Username, "b".into())]).unwrap();
        let mut f = Finding {
            site_key: "esempio.it".into(),
            source: Source::Username,
            identity_id: Some(1),
            url: None,
            item: String::new(),
            ownership: Ownership::Unknown,
            sensitive: false,
            first_seen: 1,
        };
        s.add_finding(&f).unwrap();
        s.set_ownership("esempio.it", Ownership::NotMine).unwrap();
        s.add_finding(&f).unwrap();
        f.identity_id = Some(2);
        s.add_finding(&f).unwrap();
        let all = s.findings().unwrap();
        assert_eq!(all.len(), 2);
        assert!(all.iter().all(|f| f.ownership == Ownership::NotMine));
        s.remove_identity(1).unwrap();
        assert_eq!(s.findings().unwrap().len(), 1);
    }
}
