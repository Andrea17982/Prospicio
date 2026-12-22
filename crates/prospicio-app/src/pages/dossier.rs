use prospicio_core::identity::Kind;
use prospicio_core::sources::dossier::{Dossier, Field, Public};
use prospicio_core::sources::web::{PHONE_BOOKS, XPOSED_SITE, field_search};
use rust_glass::prelude::*;

use super::Page;
use crate::app::Act;
use crate::i18n::Text;
use crate::theme::Ink;
use crate::widgets::{Solid, big_number, page_title, quiet, row};

fn field_name(t: &Text, field: Field) -> &'static str {
    match field {
        Field::Name => t.kind_name,
        Field::Phone => t.kind_phone,
        Field::Address => t.kind_address,
        Field::City => t.kind_city,
        Field::Birth => t.f_birth,
        Field::Study => t.f_study,
        Field::Work => t.f_work,
        Field::Photo => t.f_photo,
        Field::Document => t.f_document,
    }
}

fn field_icon(field: Field) -> Icon {
    match field {
        Field::Name => Icon::User,
        Field::Phone => Icon::Phone,
        Field::Address => Icon::Home,
        Field::City => Icon::Search,
        Field::Birth => Icon::Calendar,
        Field::Study => Icon::Pencil,
        Field::Work => Icon::Folder,
        Field::Photo => Icon::Eye,
        Field::Document => Icon::Layers,
    }
}

/// Confronta ciò che si vede online con ciò che la persona ha scritto in Cerca.
fn matches_mine(p: &Page, found: &Public) -> Option<bool> {
    let kind = match found.field {
        Field::Name => Kind::Name,
        Field::Phone => Kind::Phone,
        Field::Address => Kind::Address,
        Field::City => Kind::City,
        _ => return None,
    };
    let clean = |v: &str| {
        let digits: String = v.chars().filter(char::is_ascii_digit).collect();
        if kind == Kind::Phone {
            digits[digits.len().saturating_sub(9)..].to_string()
        } else {
            v.to_lowercase()
        }
    };
    let online = clean(&found.value);
    let mut mine = p.s.identities.iter().filter(|i| i.kind == kind).map(|i| clean(&i.value)).peekable();
    mine.peek()?;
    Some(mine.any(|m| online.contains(&m) || m.contains(&online)))
}

fn field_row(ui: &mut Ui, p: &mut Page, d: &Dossier, field: Field) {
    let (t, ink): (&'static Text, &Ink) = (p.t, p.ink);
    let public: Vec<&Public> = d.public.iter().filter(|x| x.field == field).collect();
    let leaks: Vec<_> = d.leaks.iter().filter(|l| l.field == field).collect();
    let name = field_name(t, field);
    let mut values: Vec<&str> = Vec::new();
    for x in &public {
        if !values.contains(&x.value.as_str()) {
            values.push(&x.value);
        }
    }
    let (title, color) = match (values.is_empty(), leaks.is_empty()) {
        (false, _) => (format!("{name} · {}", values.join(" / ")), ink.danger),
        (true, false) => (format!("{name} · {}", t.f_leaked), ink.warning),
        (true, true) if d.leaks_known => (format!("{name} · {}", t.f_none), ink.success),
        (true, true) => (format!("{name} · {}", t.f_unknown), ink.accent),
    };
    let mut detail: Vec<String> = Vec::new();
    match public.iter().filter_map(|x| matches_mine(p, x)).reduce(|a, b| a || b) {
        Some(true) => detail.push(t.f_same.into()),
        Some(false) => detail.push(t.f_other.into()),
        None => {}
    }
    for x in &public {
        let seen = match &x.year {
            Some(y) => format!("{} ({y})", x.site),
            None => x.site.to_string(),
        };
        if !detail.contains(&seen) {
            detail.push(seen);
        }
    }
    if let Some(last) = leaks.first() {
        let names: Vec<&str> = leaks.iter().take(3).map(|l| l.title.as_str()).collect();
        let count = if leaks.len() == 1 { t.f_breach } else { t.f_breaches };
        detail.push(format!("{} {count}, {} {}: {}", leaks.len(), t.f_last, last.year, names.join(", ")));
    }
    let search = field_search(&p.s.identities, field, p.view.engine);
    let page = public.first().map(|x| x.url.clone());
    let trailing = if page.is_some() { 150.0 } else { 80.0 };
    row(ui, ("field", name), Some((field_icon(field), color)), &title, &detail.join(" · "), trailing, |ui| {
        if let Some(q) = search
            && ui.add(quiet(t.search)).clicked()
        {
            p.acts.push(Act::OpenSearch(q.url));
        }
        if let Some(url) = page
            && ui.add(quiet(t.open)).clicked()
        {
            p.acts.push(Act::Open(url));
        }
    });
}

pub fn show(ui: &mut Ui, mut p: Page) {
    let t = p.t;
    page_title(ui, t.nav_dossier, t.dossier_sub);
    let running = p.view.rebuilding;
    ui.card(|ui| {
        ui.label(t.dossier_how);
        ui.caption(t.dossier_sends);
        ui.space(4.0);
        ui.horizontal(|ui| {
            if running {
                ui.spinner();
                ui.secondary(t.rebuilding);
            } else {
                let label = if p.s.verified { t.rebuild } else { t.verify };
                if ui.add(Solid { label, width: 170.0 }).clicked() {
                    p.acts.push(Act::Rebuild);
                }
            }
        });
    });
    let Some(d) = p.view.dossier.clone() else { return };

    ui.horizontal(|ui| {
        big_number(ui, &d.exposed().to_string());
        ui.vertical(ui.available_width(), |ui| {
            ui.spacing = 2.0;
            ui.strong(&format!("{} {}", t.f_exposed, Field::ALL.len()));
            ui.secondary(if d.leaks_known { t.dossier_legend } else { t.leaks_silent });
        });
    });
    ui.card(|ui| {
        ui.spacing = 0.0;
        for (n, field) in Field::ALL.into_iter().enumerate() {
            if n > 0 {
                ui.separator();
            }
            field_row(ui, &mut p, &d, field);
        }
    });

    let open: Vec<_> = d.profiles.iter().filter(|x| !x.proven).collect();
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
            for x in open {
                ui.separator();
                let icon = Some((Icon::User, p.ink.accent));
                row(ui, ("profile", &x.url), icon, x.site, &x.username, 90.0, |ui| {
                    if ui.add(quiet(t.open)).clicked() {
                        p.acts.push(Act::Open(x.url.clone()));
                    }
                });
            }
        });
    }

    section(ui, t.books, |ui| {
        ui.secondary(t.books_d);
        ui.space(8.0);
        ui.spacing = 0.0;
        for (name, url) in PHONE_BOOKS {
            ui.separator();
            row(ui, name, Some((Icon::Phone, p.ink.accent)), name, t.books_remove, 90.0, |ui| {
                if ui.add(quiet(t.open)).clicked() {
                    p.acts.push(Act::Open(url.into()));
                }
            });
        }
    });
    if ui.link(t.xposed_credit).clicked() {
        p.acts.push(Act::Open(XPOSED_SITE.into()));
    }
}
