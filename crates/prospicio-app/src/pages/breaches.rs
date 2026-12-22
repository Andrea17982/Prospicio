use prospicio_core::sources::web::HIBP_SITE;
use rust_glass::prelude::*;

use super::Page;
use crate::app::Act;
use crate::widgets::{GUTTER, columns, empty, page_title, row};

/// Traduzione dei tipi di dato più comuni; gli altri restano come li scrive la fonte.
fn class_it(name: &str) -> &str {
    match name {
        "Email addresses" => "email",
        "Passwords" => "password",
        "Usernames" => "username",
        "Names" => "nomi",
        "Phone numbers" => "telefoni",
        "Physical addresses" => "indirizzi",
        "Dates of birth" => "date di nascita",
        "IP addresses" => "indirizzi IP",
        "Genders" => "genere",
        "Geographic locations" => "luoghi",
        "Password hints" => "suggerimenti password",
        "Purchases" => "acquisti",
        "Social media profiles" => "profili social",
        "Job titles" => "lavoro",
        "Employers" => "datori di lavoro",
        "Partial credit card data" => "dati parziali della carta",
        other => other,
    }
}

pub fn show(ui: &mut Ui, p: Page) {
    let Page { s, t, ink, acts, .. } = p;
    page_title(ui, t.nav_breaches, t.breaches_sub);
    if s.breaches.is_empty() {
        empty(
            ui,
            Icon::Check,
            t.none_breaches,
            if s.hibp_key { t.none_breaches_key } else { t.none_breaches_nokey },
        );
    } else {
        ui.card(|ui| {
            ui.spacing = 0.0;
            let n = columns(ui);
            ui.grid(n, GUTTER, |ui, column| {
                for (index, b) in s.breaches.iter().skip(column).step_by(n).enumerate() {
                    if index > 0 {
                        ui.separator();
                    }
                    let classes: Vec<&str> = b
                        .breach
                        .classes
                        .iter()
                        .map(|c| if s.english { c.as_str() } else { class_it(c) })
                        .collect();
                    let date: Vec<&str> = b.breach.date.split('-').rev().collect();
                    let title = format!("{} · {}", b.breach.title, date.join("/"));
                    let detail = format!("{} · {}", b.emails.join(", "), classes.join(", "));
                    let icon = Some((Icon::Warning, ink.warning));
                    row(ui, ("breach", &b.breach.name), icon, &title, &detail, 110.0, |ui| {
                        if let Some(key) = &b.site_key
                            && ui.add(Button::new(t.delete).small()).clicked()
                        {
                            acts.push(Act::Delete(key.clone()));
                        }
                    });
                }
            });
        });
        ui.caption(t.breach_tip);
    }
    ui.horizontal(|ui| {
        if ui.add(Button::new(t.check_site).icon(Icon::Link)).clicked() {
            acts.push(Act::Open(HIBP_SITE.into()));
        }
        if !s.hibp_key && ui.add(Button::new(t.hibp_key).plain()).clicked() {
            acts.push(Act::Settings);
        }
    });
    if ui.link(t.hibp_credit).clicked() {
        acts.push(Act::Open(HIBP_SITE.into()));
    }
}
