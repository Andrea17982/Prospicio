use std::sync::Arc;

use prospicio_core::engine::{Certainty, Command, Primary, SiteRow, Snapshot, Way};
use prospicio_core::sources::Source;
use prospicio_core::store::Ownership;
use rust_glass::prelude::*;

use super::Page;
use crate::app::Act;
use crate::i18n::Text;
use crate::widgets::{GUTTER, ROW, big_number, columns, empty, page_title, quiet, row};

pub const CHECK: usize = 0;
pub const MINE: usize = 1;
pub const NOT_MINE: usize = 2;
pub const DELETED: usize = 3;
pub const NEWS: usize = 4;

const LISTS: [&str; 5] = ["list-check", "list-mine", "list-not-mine", "list-deleted", "list-news"];

/// Righe visibili, ricalcolate solo quando cambiano dati, scheda o filtro.
#[derive(Default)]
pub struct Rows {
    key: Option<(usize, usize, String)>,
    list: Vec<usize>,
}

fn segment_of(r: &SiteRow) -> usize {
    match r.ownership {
        _ if r.deleted => DELETED,
        Ownership::Unknown => CHECK,
        Ownership::Mine => MINE,
        Ownership::NotMine => NOT_MINE,
    }
}

impl Rows {
    pub fn update(&mut self, s: &Arc<Snapshot>, segment: usize, filter: &str) {
        let key = (Arc::as_ptr(s) as usize, segment, filter.to_lowercase());
        if self.key.as_ref() == Some(&key) {
            return;
        }
        let hit =
            |texts: &[&str]| key.2.is_empty() || texts.iter().any(|t| t.to_lowercase().contains(&key.2));
        self.list = if segment == NEWS {
            let all = s.newsletters.iter().enumerate();
            all.filter(|(_, n)| hit(&[&n.item.name, &n.item.host])).map(|(i, _)| i).collect()
        } else {
            let all = s.sites.iter().enumerate();
            all.filter(|(_, r)| segment_of(r) == segment && hit(&[&r.name, &r.key])).map(|(i, _)| i).collect()
        };
        self.key = Some(key);
    }
}

pub fn why(t: &Text, source: Source) -> &'static str {
    match source {
        Source::Passwords => t.why_password,
        Source::Username => t.why_username,
        Source::Breach => t.why_breach,
        Source::Email => t.why_email,
        Source::Mailbox => t.why_mailbox,
        Source::Manual => t.why_manual,
    }
}

pub fn reasons(t: &Text, r: &SiteRow) -> String {
    let mut parts: Vec<String> = Vec::new();
    for reason in &r.reasons {
        let part = match &reason.identity {
            Some(i) => format!("{} {i}", why(t, reason.source)),
            None => why(t, reason.source).to_string(),
        };
        if !parts.contains(&part) {
            parts.push(part);
        }
    }
    parts.join(" · ")
}

fn certainty(t: &Text, c: Certainty) -> &'static str {
    match c {
        Certainty::Certain => t.certain,
        Certainty::Likely => t.likely,
        Certainty::ToCheck => t.unsure,
    }
}

/// Newsletter da cui si può uscire senza aprire pagine.
pub fn direct(s: &Snapshot) -> Vec<String> {
    s.newsletters
        .iter()
        .filter(|n| n.item.left_at.is_none() && matches!(n.way, Way::OneClick | Way::Mail))
        .map(|n| n.item.host.clone())
        .collect()
}

pub fn header(ui: &mut Ui, p: &mut Page) {
    let (s, t) = (p.s, p.t);
    page_title(ui, t.nav_accounts, if p.view.segment == CHECK { t.maybe_other } else { "" });
    ui.horizontal(|ui| {
        big_number(ui, &s.sites.len().to_string());
        ui.vertical(ui.available_width(), |ui| {
            ui.spacing = 2.0;
            ui.strong(if s.sites.len() == 1 { t.account_found } else { t.accounts_found });
            let check = s.sites.iter().filter(|r| segment_of(r) == CHECK).count();
            let open = s.sites.iter().filter(|r| matches!(r.primary, Primary::Follow(_))).count();
            let cases = if open == 1 { t.open_case } else { t.open_cases };
            ui.secondary(&format!("{check} {} · {open} {cases}", t.to_check));
        });
    });
    let labels = [t.seg_check, t.seg_mine, t.seg_not, t.seg_deleted, t.seg_news];
    if ui.add(Segmented::new(&mut p.view.segment, &labels).fit()).changed() {
        p.view.selected.clear();
    }
    ui.search_field(&mut p.view.filter, t.filter);
}

pub fn list(ui: &mut Ui, p: Page, rows: &Rows) {
    let Page { s, t, ink, view, acts } = p;
    if rows.list.is_empty() {
        let detail = if view.segment == NEWS { t.none_news } else { t.none_accounts };
        empty(ui, Icon::User, t.none_here, detail);
        return;
    }
    let height = ui.available_height();
    let segment = view.segment;
    ui.spacing = 0.0;
    let area = ScrollArea::new().id(LISTS[segment]).height(height).insets(4.0, 120.0).fade(14.0, 90.0);
    let n = columns(ui);
    area.show_rows(ui, ROW, rows.list.len().div_ceil(n), |ui, range| {
        let width = (ui.available_width() - GUTTER * (n - 1) as f32) / n as f32;
        for index in range {
            let full = ui.allocate(vec2(ui.available_width(), ROW));
            for (column, &i) in rows.list.iter().skip(index * n).take(n).enumerate() {
                let x = full.min.x + column as f32 * (width + GUTTER);
                let cell = Rect::from_min_size(vec2(x, full.min.y), vec2(width, ROW));
                // Lo stesso nome in ogni riga: le chiavi dei siti distinguono già i comandi.
                ui.in_rect("cell", cell, |ui| {
                    let r = if segment == NEWS {
                        newsletter(ui, s, t, ink, i, acts)
                    } else {
                        account(ui, s, t, ink, i, view, acts)
                    };
                    let line = Rect { min: vec2(r.min.x, r.max.y - 1.0), max: r.max };
                    let color = ui.surface.separator_color();
                    ui.painter().fill(line, 0.0, color);
                });
            }
        }
    });
}

fn newsletter(
    ui: &mut Ui,
    s: &Snapshot,
    t: &Text,
    ink: &crate::theme::Ink,
    i: usize,
    acts: &mut Vec<Act>,
) -> Rect {
    let n = &s.newsletters[i];
    let mut detail = format!("{} · {} {}", n.item.host, n.item.messages, t.messages);
    if n.item.receipt {
        detail = format!("{} · {detail}", t.maybe_paid);
    }
    let icon = if n.item.left_at.is_some() { (Icon::Check, ink.success) } else { (Icon::Mail, ink.accent) };
    row(ui, ("news", &n.item.host), Some(icon), &n.item.name, &detail, 150.0, |ui| {
        if n.item.left_at.is_some() {
            ui.secondary(t.left);
            return;
        }
        let label = match n.way {
            Way::OneClick | Way::Mail => t.unsubscribe,
            Way::Page => t.open_page,
            Way::None => return,
        };
        if ui.add(Button::new(label).small()).clicked() {
            acts.push(Act::Send(Command::Unsubscribe(vec![n.item.host.clone()])));
        }
    })
}

fn account(
    ui: &mut Ui,
    s: &Snapshot,
    t: &Text,
    ink: &crate::theme::Ink,
    i: usize,
    view: &mut crate::app::View,
    acts: &mut Vec<Act>,
) -> Rect {
    let r = &s.sites[i];
    if r.sensitive && !view.revealed.contains(&r.key) {
        return row(ui, ("site", &r.key), Some((Icon::Eye, ink.warning)), t.hidden, "", 110.0, |ui| {
            if ui.add(quiet(t.show)).clicked() {
                view.revealed.insert(r.key.clone());
            }
        });
    }
    let detail = format!("{} · {}", certainty(t, r.certainty), reasons(t, r));
    let icon = match r.certainty {
        _ if r.deleted => (Icon::Check, ink.success),
        Certainty::ToCheck => (Icon::Search, ink.warning),
        _ => (Icon::User, ink.accent),
    };
    let selectable = matches!(r.primary, Primary::Delete | Primary::Request | Primary::HowTo);
    let trailing = if r.primary == Primary::AskOwner { 210.0 } else { 190.0 };
    row(ui, ("site", &r.key), Some(icon), &r.name, &detail, trailing, |ui| {
        if selectable {
            let mut on = view.selected.contains(&r.key);
            if ui.checkbox(&mut on, "").changed() {
                if on {
                    view.selected.insert(r.key.clone());
                } else {
                    view.selected.remove(&r.key);
                }
            }
        }
        let own = |value| Act::Send(Command::SetOwnership(vec![r.key.clone()], value));
        let label = match r.primary {
            Primary::AskOwner => {
                if ui.add(Button::new(t.is_mine).small()).clicked() {
                    acts.push(own(Ownership::Mine));
                }
                if ui.add(quiet(t.not_mine)).clicked() {
                    acts.push(own(Ownership::NotMine));
                }
                return;
            }
            Primary::Nothing => {
                if r.ownership == Ownership::NotMine && ui.add(quiet(t.is_mine)).clicked() {
                    acts.push(own(Ownership::Mine));
                }
                return;
            }
            Primary::Delete => t.delete,
            Primary::Request => t.request,
            Primary::HowTo => t.how_to,
            Primary::Follow(_) => t.follow,
        };
        if ui.add(Button::new(label).small()).clicked() {
            acts.push(match r.primary {
                Primary::Follow(id) => Act::ShowCase(id),
                _ => Act::Delete(r.key.clone()),
            });
        }
    })
}
