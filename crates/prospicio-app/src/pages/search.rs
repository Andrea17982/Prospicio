use prospicio_core::engine::{Command, Snapshot};
use prospicio_core::identity::{Kind, parse_many};
use rust_glass::prelude::*;

use super::Page;
use crate::app::Act;
use crate::i18n::Text;
use crate::widgets::{Solid, page_title, quiet, row, toggle_row};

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

fn usage(t: &Text, kind: Kind, verified: bool) -> &'static str {
    match kind {
        Kind::Email if verified => t.use_verified,
        Kind::Email => t.use_email,
        Kind::Username => t.use_username,
        Kind::Name => t.use_name,
        Kind::Note | Kind::Site => t.use_note,
        _ => t.use_other,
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
                acts.push(Act::Send(Command::AddIdentities(ok)));
            }
        }
    });

    section(ui, t.your_data, |ui| {
        ui.spacing = 0.0;
        if s.identities.is_empty() {
            ui.space(8.0);
            ui.secondary(t.no_data);
        }
        for (n, i) in s.identities.iter().enumerate() {
            if n > 0 {
                ui.separator();
            }
            let verified = i.verified_at.is_some();
            let color = if verified { ink.success } else { ink.accent };
            let icon = if verified { Icon::Check } else { kind_icon(i.kind) };
            let can_verify = i.kind == Kind::Email && !verified;
            let trailing = if can_verify { 210.0 } else { 90.0 };
            row(
                ui,
                ("id", i.id),
                Some((icon, color)),
                &i.value,
                usage(t, i.kind, verified),
                trailing,
                |ui| {
                    if can_verify && ui.add(quiet(t.verify)).clicked() {
                        acts.push(Act::Verify(i.value.clone()));
                    }
                    if ui.add(quiet(t.remove)).clicked() {
                        acts.push(Act::Send(Command::RemoveIdentity(i.id)));
                    }
                },
            );
        }
    });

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
