use std::collections::BTreeMap;
use std::hash::Hash;

use prospicio_core::identity::{Identity, Kind, normalize};
use prospicio_core::sources::dossier::{Dossier, Field, Public};
use prospicio_core::sources::web::{PHONE_BOOKS, XPOSED_SITE};
use rust_glass::prelude::*;

use super::Page;
use crate::app::Act;
use crate::i18n::Text;
use crate::widgets::{GUTTER, Solid, big_number, columns, elide, page_title, quiet, row};

/// Campi della scheda, nell'ordine in cui si leggono.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Name,
    Email,
    Username,
    Phone,
    City,
    Address,
    Birth,
    Study,
    Work,
}

impl Slot {
    pub const ALL: [Slot; 9] = [
        Slot::Name,
        Slot::Email,
        Slot::Username,
        Slot::Phone,
        Slot::City,
        Slot::Address,
        Slot::Birth,
        Slot::Study,
        Slot::Work,
    ];

    /// Tipo di dato con cui si ricorda in Cerca. Gli altri campi restano solo in memoria.
    fn kind(self) -> Option<Kind> {
        Some(match self {
            Slot::Name => Kind::Name,
            Slot::Email => Kind::Email,
            Slot::Username => Kind::Username,
            Slot::Phone => Kind::Phone,
            Slot::City => Kind::City,
            Slot::Address => Kind::Address,
            Slot::Birth | Slot::Study | Slot::Work => return None,
        })
    }

    fn field(self) -> Option<Field> {
        Some(match self {
            Slot::Name => Field::Name,
            Slot::Phone => Field::Phone,
            Slot::City => Field::City,
            Slot::Address => Field::Address,
            Slot::Birth => Field::Birth,
            Slot::Study => Field::Study,
            Slot::Work => Field::Work,
            Slot::Email | Slot::Username => return None,
        })
    }

    pub fn label(self, t: &Text) -> &'static str {
        match self {
            Slot::Name => t.kind_name,
            Slot::Email => t.kind_email,
            Slot::Username => t.kind_username,
            Slot::Phone => t.kind_phone,
            Slot::City => t.kind_city,
            Slot::Address => t.kind_address,
            Slot::Birth => t.f_birth,
            Slot::Study => t.f_study,
            Slot::Work => t.f_work,
        }
    }
}

/// Più valori nello stesso campo si separano con il punto e virgola. La virgola può far parte di un indirizzo.
fn split(slot: Slot, text: &str) -> Vec<String> {
    let comma = matches!(slot, Slot::Email | Slot::Username | Slot::Phone);
    let parts = text.split(|c| c == ';' || (comma && c == ',')).map(str::trim);
    parts.filter(|p| !p.is_empty()).map(String::from).collect()
}

#[derive(Default)]
pub struct Form {
    pub texts: [String; 9],
    /// Campi riempiti da Prospicio e non toccati dalla persona.
    pub auto: [bool; 9],
    seen: BTreeMap<i64, (Kind, String)>,
}

impl Form {
    pub fn values(&self, slot: Slot) -> Vec<String> {
        split(slot, &self.texts[slot as usize])
    }

    /// Porta nella scheda i dati aggiunti in Cerca e toglie quelli rimossi.
    pub fn sync(&mut self, identities: &[Identity]) {
        let now: BTreeMap<i64, (Kind, String)> =
            identities.iter().map(|i| (i.id, (i.kind, i.value.clone()))).collect();
        if now == self.seen {
            return;
        }
        for slot in Slot::ALL {
            let n = slot as usize;
            let of = |m: &BTreeMap<i64, (Kind, String)>, other: &BTreeMap<i64, (Kind, String)>| {
                let new = m.iter().filter(|(id, v)| other.get(id) != Some(v) && Some(v.0) == slot.kind());
                new.map(|(_, v)| v.1.clone()).collect::<Vec<_>>()
            };
            let (added, removed) = (of(&now, &self.seen), of(&self.seen, &now));
            if added.is_empty() && removed.is_empty() {
                continue;
            }
            let mut list = if self.auto[n] { Vec::new() } else { self.values(slot) };
            list.retain(|v| !removed.contains(v));
            for v in added {
                if !list.contains(&v) {
                    list.push(v);
                }
            }
            self.texts[n] = list.join("; ");
            self.auto[n] = false;
        }
        self.seen = now;
    }

    /// Prepara l'analisi: svuota i campi riempiti dalla volta prima e restituisce i dati nuovi da
    /// ricordare, oppure il campo che contiene un valore non valido.
    pub fn submit(&mut self) -> Result<Vec<(Kind, String)>, Slot> {
        let mut new = Vec::new();
        for slot in Slot::ALL {
            let n = slot as usize;
            if std::mem::take(&mut self.auto[n]) {
                self.texts[n].clear();
            }
            let Some(kind) = slot.kind() else { continue };
            let mut list = Vec::new();
            for raw in self.values(slot) {
                let value = normalize(kind, &raw).ok_or(slot)?;
                if !self.seen.values().any(|(k, v)| *k == kind && *v == value) {
                    new.push((kind, value.clone()));
                }
                list.push(value);
            }
            self.texts[n] = list.join("; ");
        }
        Ok(new)
    }

    /// Riempie solo i campi lasciati vuoti.
    pub fn fill(&mut self, d: &Dossier) {
        for slot in Slot::ALL {
            let n = slot as usize;
            if !self.texts[n].trim().is_empty() {
                continue;
            }
            let mut values: Vec<&str> = Vec::new();
            let found: Vec<&str> = match slot.field() {
                Some(f) => d.public.iter().filter(|p| p.field == f).map(|p| p.value.as_str()).collect(),
                None if slot == Slot::Username => {
                    d.profiles.iter().filter(|p| p.proven).map(|p| p.username.as_str()).collect()
                }
                None => Vec::new(),
            };
            for v in found {
                if !values.iter().any(|x| x.eq_ignore_ascii_case(v)) {
                    values.push(v);
                }
            }
            self.auto[n] = !values.is_empty();
            self.texts[n] = values.join("; ");
        }
    }
}

/// Il valore online corrisponde a uno di quelli scritti dalla persona.
fn same(slot: Slot, mine: &[String], online: &str) -> bool {
    let clean = |v: &str| {
        if slot == Slot::Phone {
            let digits: String = v.chars().filter(char::is_ascii_digit).collect();
            digits[digits.len().saturating_sub(9)..].to_string()
        } else {
            v.to_lowercase()
        }
    };
    let online = clean(online);
    mine.iter().map(|m| clean(m)).any(|m| online.contains(&m) || m.contains(&online))
}

/// Icona, colore e testo sotto un campo.
fn outcome(p: &Page, d: Option<&Dossier>, slot: Slot) -> Option<(Icon, Color, String)> {
    let (t, ink, form) = (p.t, p.ink, &p.view.form);
    let mine = form.values(slot);
    if slot == Slot::Email {
        let verified = |v: &String| {
            let v = v.to_lowercase();
            p.s.identities.iter().any(|i| i.kind == Kind::Email && i.verified_at.is_some() && i.value == v)
        };
        return Some(if mine.is_empty() {
            (Icon::Info, ink.accent, t.form_mail.into())
        } else if mine.iter().all(verified) {
            (Icon::Check, ink.success, t.form_verified.into())
        } else if mine.iter().any(verified) {
            (Icon::Info, ink.warning, t.form_partly.into())
        } else {
            (Icon::Info, ink.warning, t.form_verify.into())
        });
    }
    if p.view.rebuilding {
        return mine.is_empty().then(|| (Icon::Search, ink.accent, t.form_wait.into()));
    }
    let d = d?;
    let Some(field) = slot.field() else {
        let sites: Vec<&str> = d.profiles.iter().filter(|x| x.proven).map(|x| x.site).collect();
        return Some(if sites.is_empty() {
            (Icon::Check, ink.success, t.form_none.into())
        } else {
            (Icon::Eye, ink.danger, format!("{}: {}", t.form_found, sites.join(", ")))
        });
    };
    let public: Vec<&Public> = d.public.iter().filter(|x| x.field == field).collect();
    let mut sites: Vec<String> = Vec::new();
    for x in &public {
        let site = match &x.year {
            Some(y) => format!("{} ({y})", x.site),
            None => x.site.to_string(),
        };
        if !sites.contains(&site) {
            sites.push(site);
        }
    }
    let sites = sites.join(", ");
    let leaks: Vec<_> = d.leaks.iter().filter(|l| l.field == field).collect();
    let leaked = leaks.first().map(|l| {
        let more = if leaks.len() > 1 { format!(" +{}", leaks.len() - 1) } else { String::new() };
        format!("{} ({}){more}", l.title, l.year)
    });
    let auto = form.auto[slot as usize];
    Some(match (public.first(), leaked) {
        (Some(_), _) if auto || mine.is_empty() => {
            (Icon::Eye, ink.danger, format!("{}: {sites}", t.form_found))
        }
        (Some(_), _) if public.iter().any(|x| same(slot, &mine, &x.value)) => {
            (Icon::Eye, ink.danger, format!("{}: {sites}", t.form_same))
        }
        (Some(x), _) => (Icon::Info, ink.warning, format!("{} «{}», {sites}", t.form_other, x.value)),
        (None, Some(l)) => (Icon::Warning, ink.warning, format!("{}: {l}", t.form_leaked)),
        (None, None) => (Icon::Check, ink.success, t.form_none.into()),
    })
}

fn cell(ui: &mut Ui, p: &mut Page, d: Option<&Dossier>, slot: Slot, width: f32) {
    let t = p.t;
    let label = slot.label(t);
    let n = slot as usize;
    let info = outcome(p, d, slot);
    let page = d.and_then(|d| d.public.iter().find(|x| Some(x.field) == slot.field())).map(|x| x.url.clone());
    ui.vertical(width, |ui| {
        ui.spacing = 5.0;
        ui.strong(label);
        let hint = match slot {
            Slot::Email => t.form_mail_hint,
            Slot::Username => t.form_many_hint,
            _ => "",
        };
        ui.add_enabled(!p.view.rebuilding, |ui| {
            let r = ui.add(TextEdit::new(&mut p.view.form.texts[n]).hint(hint).width(width));
            ui.ctx.access_label(r.id, label);
            if r.changed {
                p.view.form.auto[n] = false;
            }
        });
        let r = ui.allocate(vec2(width, 20.0));
        let Some((icon, color, text)) = info else { return };
        let link = if page.is_some() { 60.0 } else { 0.0 };
        let line = elide(ui, &text, &TextStyle::new(12.5), width - 22.0 - link);
        let mut paint = ui.painter();
        paint.icon(vec2(r.min.x + 9.0, r.center().y), 14.0, icon, color);
        paint.text(vec2(r.min.x + 22.0, r.center().y - line.size.y * 0.5), &line, color);
        if let Some(url) = page {
            let area = Rect { min: vec2(r.max.x - link, r.min.y - 4.0), max: vec2(r.max.x, r.max.y + 4.0) };
            ui.in_rect(("open", n), area, |ui| {
                ui.horizontal_right(|ui| {
                    if ui.add(quiet(t.open)).clicked() {
                        p.acts.push(Act::Open(url));
                    }
                });
            });
        }
    });
}

fn link_row(ui: &mut Ui, p: &mut Page, key: impl Hash, icon: Icon, title: &str, detail: &str, url: &str) {
    row(ui, key, Some((icon, p.ink.accent)), title, detail, 90.0, |ui| {
        if ui.add(quiet(p.t.open)).clicked() {
            p.acts.push(Act::Open(url.into()));
        }
    });
}

pub fn show(ui: &mut Ui, mut p: Page) {
    let t = p.t;
    p.view.form.sync(&p.s.identities);
    page_title(ui, t.nav_dossier, t.dossier_sub);
    let running = p.view.rebuilding;
    let d = p.view.dossier.clone().filter(|_| !running);

    if let Some(d) = &d {
        ui.horizontal(|ui| {
            big_number(ui, &d.exposed().to_string());
            ui.vertical(ui.available_width(), |ui| {
                ui.spacing = 2.0;
                ui.strong(&format!("{} {}", t.f_exposed, Field::ALL.len()));
                ui.secondary(if d.leaks_known { t.dossier_legend } else { t.leaks_silent });
                if !d.silent.is_empty() {
                    ui.secondary(&format!("{}: {}", t.form_silent, d.silent.join(", ")));
                }
            });
        });
    }
    ui.card(|ui| {
        ui.spacing = 12.0;
        let n = columns(ui) + 1;
        let width = (ui.available_width() - GUTTER * (n - 1) as f32) / n as f32;
        for line in Slot::ALL.chunks(n) {
            ui.horizontal(|ui| {
                ui.spacing = GUTTER;
                for slot in line {
                    cell(ui, &mut p, d.as_deref(), *slot, width);
                }
            });
        }
        ui.horizontal(|ui| {
            if running {
                ui.spinner();
                ui.secondary(t.rebuilding);
            } else if ui.add(Solid { label: t.rebuild, width: 220.0 }).clicked() {
                p.acts.push(Act::Rebuild);
            }
        });
        ui.caption(t.dossier_sends);
    });
    let Some(d) = d else { return };

    let others: Vec<_> = [(Field::Photo, t.f_photo), (Field::Document, t.f_document)]
        .into_iter()
        .filter_map(|(f, name)| Some((name, d.leaks.iter().find(|l| l.field == f)?)))
        .collect();
    let open: Vec<_> = d.profiles.iter().filter(|x| !x.proven).collect();
    let n = if others.is_empty() && open.is_empty() { 1 } else { columns(ui) };
    ui.grid(n, GUTTER, |ui, column| {
        if column == 0 {
            if !others.is_empty() {
                section(ui, t.form_others, |ui| {
                    ui.spacing = 0.0;
                    for (n, (name, l)) in others.iter().enumerate() {
                        if n > 0 {
                            ui.separator();
                        }
                        let detail = format!("{} ({})", l.title, l.year);
                        row(ui, name, Some((Icon::Warning, p.ink.warning)), name, &detail, 0.0, |_| {});
                    }
                });
            }
            if !open.is_empty() {
                section(ui, t.to_prove, |ui| {
                    ui.secondary(t.to_prove_d);
                    ui.horizontal(|ui| {
                        ui.strong(&d.code);
                        if ui.add(quiet(t.copy)).clicked() {
                            ui.ctx.copy_text(d.code.clone());
                            p.acts.push(Act::Toast(Icon::Copy, t.copied.into()));
                        }
                    });
                    ui.spacing = 0.0;
                    for x in &open {
                        ui.separator();
                        link_row(ui, &mut p, ("profile", &x.url), Icon::User, x.site, &x.username, &x.url);
                    }
                });
            }
        }
        if column + 1 == n {
            section(ui, t.books, |ui| {
                ui.secondary(t.books_d);
                ui.space(8.0);
                ui.spacing = 0.0;
                for (name, url) in PHONE_BOOKS {
                    ui.separator();
                    link_row(ui, &mut p, name, Icon::Phone, name, t.books_remove, url);
                }
            });
        }
    });
    if ui.link(t.xposed_credit).clicked() {
        p.acts.push(Act::Open(XPOSED_SITE.into()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(id: i64, kind: Kind, value: &str) -> Identity {
        Identity { id, kind, value: value.into(), verified_at: None }
    }

    #[test]
    fn fills_only_what_was_left_empty() {
        let mut f = Form::default();
        f.sync(&[id(1, Kind::City, "Bari"), id(2, Kind::Username, "maria")]);
        f.texts[Slot::Phone as usize] = "333 123 4567".into();
        assert_eq!(f.submit(), Ok(vec![(Kind::Phone, "3331234567".into())]));
        let public = |field, value: &str| Public {
            field,
            value: value.into(),
            site: "GitHub",
            url: String::new(),
            year: None,
        };
        let d = Dossier {
            public: vec![public(Field::City, "Lecce"), public(Field::Work, "Bottega")],
            ..Dossier::default()
        };
        f.fill(&d);
        assert_eq!(f.texts[Slot::City as usize], "Bari");
        assert_eq!(f.texts[Slot::Work as usize], "Bottega");
        assert!(f.auto[Slot::Work as usize] && !f.auto[Slot::City as usize]);
        assert!(f.texts[Slot::Address as usize].is_empty());
        // Una nuova analisi non scambia per propri i valori trovati prima.
        assert!(f.submit().is_ok());
        assert!(f.texts[Slot::Work as usize].is_empty());
        // Un dato tolto da Cerca sparisce anche dalla scheda.
        f.sync(&[id(1, Kind::City, "Bari")]);
        assert!(f.texts[Slot::Username as usize].is_empty());
        f.texts[Slot::Email as usize] = "senza chiocciola".into();
        assert_eq!(f.submit(), Err(Slot::Email));
    }

    #[test]
    fn compares_phones_with_and_without_prefix() {
        assert!(same(Slot::Phone, &["3331234567".into()], "+39 333 1234567"));
        assert!(!same(Slot::City, &["Bari".into()], "Lecce"));
        assert!(!same(Slot::City, &[], "Lecce"));
        assert_eq!(split(Slot::Address, "Via Roma 1, Bari"), ["Via Roma 1, Bari"]);
        assert_eq!(split(Slot::Username, "a, b;c"), ["a", "b", "c"]);
    }
}
