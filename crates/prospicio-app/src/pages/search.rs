use prospicio_core::engine::{Command, Groups, Snapshot};
use prospicio_core::identity::{Identity, Kind, parse_many};
use rust_glass::prelude::*;

use super::Page;
use crate::app::Act;
use crate::i18n::Text;
use crate::theme::Ink;
use crate::widgets::{GUTTER, Group, Solid, columns, group, item, page_title, quiet, row, toggle_row};

pub fn kind_name(t: &Text, kind: Kind) -> &'static str {
    match kind {
        Kind::Email => t.kind_email,
        Kind::Username => t.kind_username,
        Kind::Name => t.kind_name,
        Kind::Nickname => t.kind_nickname,
        Kind::Phone => t.kind_phone,
        Kind::City => t.kind_city,
        Kind::Address => t.kind_address,
        Kind::Site => t.kind_site,
        Kind::Note => t.kind_note,
    }
}

fn kind_icon(kind: Kind) -> Icon {
    match kind {
        Kind::Email => Icon::Mail,
        Kind::Username => Icon::User,
        Kind::Name | Kind::Nickname => Icon::Pencil,
        Kind::Phone => Icon::Phone,
        Kind::City | Kind::Address => Icon::Home,
        Kind::Site => Icon::Link,
        Kind::Note => Icon::Info,
    }
}

/// Tipi di dato mostrati insieme. Il primo dà il nome al gruppo nelle preferenze.
const GROUPS: [&[Kind]; 7] = [
    &[Kind::Email],
    &[Kind::Username],
    &[Kind::Phone],
    &[Kind::Name, Kind::Nickname],
    &[Kind::City, Kind::Address],
    &[Kind::Site],
    &[Kind::Note],
];

/// Titolo del gruppo e a cosa servono i suoi dati.
fn group_text(t: &Text, group: Kind) -> (&'static str, &'static str) {
    match group {
        Kind::Email => (t.kind_email, t.use_email),
        Kind::Username => (t.kind_username, t.use_username),
        Kind::Name | Kind::Nickname => (t.grp_names, t.use_name),
        Kind::Phone => (t.grp_phones, t.use_other),
        Kind::City | Kind::Address => (t.grp_places, t.use_other),
        Kind::Site => (t.grp_sites, t.use_note),
        Kind::Note => (t.grp_notes, t.use_note),
    }
}

fn flip(list: &mut Vec<Kind>, kind: Kind) {
    if list.contains(&kind) {
        list.retain(|k| *k != kind);
    } else {
        list.push(kind);
    }
}

pub fn count_text(s: &Snapshot, t: &Text) -> String {
    let mut parts = Vec::new();
    for kind in Kind::ALL {
        let n = s.identities.iter().filter(|i| i.kind == kind).count();
        if n > 0 {
            parts.push(format!("{n} {}", kind_name(t, kind).to_lowercase()));
        }
    }
    parts.join(" · ")
}

pub fn show(ui: &mut Ui, p: Page) {
    let Page { s, t, ink, view, acts } = p;
    page_title(ui, t.search_title, t.search_sub);

    ui.card(|ui| {
        let kinds: Vec<&str> =
            std::iter::once(t.kind_auto).chain(Kind::ALL.iter().map(|k| kind_name(t, *k))).collect();
        let mut submit = false;
        let enter = ui.ctx.input.key(rust_glass::input::Key::Enter);
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 150.0 - 110.0 - 20.0).max(120.0);
            let field =
                ui.add(TextEdit::new(&mut view.input).hint(t.input_hint).icon(Icon::Plus).width(width));
            ui.ctx.access_label(field.id, t.input_hint);
            // Con Invio il campo perde il fuoco: conta quello del fotogramma precedente.
            submit = enter && view.typing;
            view.typing = field.focused;
            if submit {
                ui.ctx.set_focus(Some(field.id));
                view.typing = true;
            }
            ComboBox::new(&mut view.kind, &kinds).width(150.0).show(ui);
            submit |= ui.add(Solid { label: t.add, width: 110.0 }).clicked();
        });
        ui.caption(t.input_note);
        if submit && !view.input.trim().is_empty() {
            let forced = view.kind.checked_sub(1).map(|i| Kind::ALL[i]);
            let (ok, bad) = parse_many(&view.input, forced);
            view.input = bad.join(", ");
            if !bad.is_empty() {
                acts.push(Act::Toast(Icon::Warning, format!("{}: {}", t.n_bad, bad.join(", "))));
            }
            if !ok.is_empty() {
                // Un dato appena aggiunto si deve vedere.
                let mut groups = s.groups.clone();
                let added = |g: &Kind| {
                    GROUPS.iter().any(|kinds| kinds[0] == *g && ok.iter().any(|(k, _)| kinds.contains(k)))
                };
                groups.closed.retain(|g| !added(g));
                groups.hidden.retain(|g| !added(g));
                if groups != s.groups {
                    acts.push(Act::Send(Command::SetGroups(groups)));
                }
                acts.push(Act::Send(Command::AddIdentities(ok)));
            }
        }
    });

    let n = columns(ui);
    ui.grid(n, GUTTER, |ui, i| {
        if i == 0 {
            ui.card(|ui| data(ui, s, t, ink, acts));
        }
        if i + 1 == n {
            places(ui, s, t, ink, acts);
        }
    });
}

fn places(ui: &mut Ui, s: &Snapshot, t: &Text, ink: &Ink, acts: &mut Vec<Act>) {
    section(ui, t.places, |ui| {
        ui.spacing = 0.0;
        let mut e = s.enabled;
        let breaches = if s.hibp_key { t.src_breaches_d } else { t.src_breaches_nokey };
        let mailbox = if s.mailboxes.is_empty() { t.src_mailbox_none } else { t.src_mailbox_d };
        toggle_row(
            ui,
            "src-user",
            (Icon::User, ink.accent),
            t.src_username,
            t.src_username_d,
            &mut e.username,
        );
        ui.separator();
        toggle_row(ui, "src-mail", (Icon::Mail, ink.accent), t.src_email, t.src_email_d, &mut e.email);
        ui.separator();
        toggle_row(ui, "src-breach", (Icon::Warning, ink.accent), t.src_breaches, breaches, &mut e.breaches);
        ui.separator();
        toggle_row(ui, "src-box", (Icon::Folder, ink.accent), t.src_mailbox, mailbox, &mut e.mailbox);
        ui.separator();
        let icon = Some((Icon::Download, ink.accent));
        row(ui, "src-csv", icon, t.src_passwords, t.src_passwords_d, 110.0, |ui| {
            if ui.add(Button::new(t.import).small()).clicked() {
                acts.push(Act::PickCsv);
            }
        });
        if e != s.enabled {
            acts.push(Act::Send(Command::SetEnabled(e)));
        }
    });
}

/// I dati inseriti, raccolti in gruppi che si possono chiudere o nascondere.
fn data(ui: &mut Ui, s: &Snapshot, t: &Text, ink: &Ink, acts: &mut Vec<Act>) {
    let present: Vec<(Kind, Vec<&Identity>)> = GROUPS
        .iter()
        .map(|kinds| (kinds[0], s.identities.iter().filter(|i| kinds.contains(&i.kind)).collect()))
        .filter(|(_, list): &(Kind, Vec<&Identity>)| !list.is_empty())
        .collect();
    let mut groups = s.groups.clone();
    ui.horizontal(|ui| {
        let width = ui.available_width() - 50.0;
        ui.vertical(width, |ui| {
            let style = TextStyle::new(ui.ctx.theme.body_size + 1.0).weight(Weight::Semibold);
            let color = ui.surface.text_color();
            ui.styled_text(t.your_data, style, color);
        });
        if !present.is_empty() {
            menu(ui, t, &present, &mut groups);
        }
    });
    ui.spacing = 0.0;
    if present.is_empty() {
        ui.secondary(t.no_data);
    }
    let mut first = true;
    for (kind, list) in &present {
        if s.groups.hidden.contains(kind) {
            continue;
        }
        if !std::mem::take(&mut first) {
            ui.separator();
        }
        let (title, detail) = group_text(t, *kind);
        let look = Group { icon: (kind_icon(*kind), ink.accent), title, detail, count: list.len() };
        let open = !s.groups.closed.contains(kind);
        let pressed = group(ui, kind.key(), open, look, |ui| {
            for i in list {
                entry(ui, t, ink, i, acts);
            }
        });
        if pressed {
            flip(&mut groups.closed, *kind);
        }
    }
    let hidden = present.iter().filter(|(k, _)| s.groups.hidden.contains(k));
    let hidden: Vec<&str> = hidden.map(|(k, _)| group_text(t, *k).0).collect();
    if !hidden.is_empty() {
        ui.space(8.0);
        ui.caption(&format!("{} {}", t.groups_hidden, hidden.join(", ")));
    }
    if groups != s.groups {
        acts.push(Act::Send(Command::SetGroups(groups)));
    }
}

fn menu(ui: &mut Ui, t: &Text, present: &[(Kind, Vec<&Identity>)], groups: &mut Groups) {
    let mut done = false;
    let button = MenuButton::new("").icon(Icon::Sliders).menu_width(260.0).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.space(12.0);
            ui.caption(t.groups);
        });
        for (kind, _) in present {
            let shown = !groups.hidden.contains(kind);
            let item = MenuItem::new(group_text(t, *kind).0).icon(kind_icon(*kind)).checked(shown);
            if ui.add(item).clicked() {
                flip(&mut groups.hidden, *kind);
            }
        }
        ui.separator();
        if ui.add(MenuItem::new(t.open_all)).clicked() {
            groups.closed.clear();
            done = true;
        }
        if ui.add(MenuItem::new(t.close_all)).clicked() {
            groups.closed = present.iter().map(|(k, _)| *k).collect();
            done = true;
        }
    });
    ui.ctx.access_label(button.id, t.groups);
    if done {
        ui.ctx.set_popup(button.id, false);
    }
}

fn entry(ui: &mut Ui, t: &Text, ink: &Ink, i: &Identity, acts: &mut Vec<Act>) {
    let email = i.kind == Kind::Email;
    item(ui, i.id, &i.value, if email { 210.0 } else { 90.0 }, |ui| {
        if email && i.verified_at.is_some() {
            ui.styled_text(t.form_verified, TextStyle::new(12.5), ink.success);
        } else if email && ui.add(quiet(t.verify)).clicked() {
            acts.push(Act::Verify(i.value.clone()));
        }
        if ui.add(quiet(t.remove)).clicked() {
            acts.push(Act::Send(Command::RemoveIdentity(i.id)));
        }
    });
}
