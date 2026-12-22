use prospicio_core::dates::now;
use prospicio_core::engine::{CaseRow, Command, date_text};
use prospicio_core::removal::cases::{Action, CaseKind, ClosedBy, Group, State};
use prospicio_core::sources::web::GARANTE;
use rust_glass::prelude::*;

use super::Page;
use crate::app::Act;
use crate::i18n::Text;
use crate::theme::Ink;
use crate::widgets::{GUTTER, columns, empty, page_title, row};

pub fn state_name(t: &Text, state: State) -> &'static str {
    match state {
        State::Todo => t.st_todo,
        State::InProgress => t.st_progress,
        State::Sent => t.st_sent,
        State::Waiting => t.st_waiting,
        State::Expired => t.st_expired,
        State::Refused => t.st_refused,
        State::ToVerify => t.st_verify,
        State::StillPresent => t.st_present,
        State::Done => t.st_done,
    }
}

pub fn kind_name(t: &Text, kind: CaseKind) -> &'static str {
    match kind {
        CaseKind::Delete => t.case_delete,
        CaseKind::Access => t.case_access,
        CaseKind::Page => t.case_page,
    }
}

fn next_step(t: &Text, c: &CaseRow) -> String {
    match c.case.state {
        State::Todo => t.nx_todo.into(),
        State::InProgress => t.nx_progress.into(),
        State::Sent | State::Waiting => {
            format!("{} {}.", t.nx_due, c.case.due_at.map(date_text).unwrap_or_default())
        }
        State::Expired => t.nx_expired.into(),
        State::Refused => t.nx_refused.into(),
        State::ToVerify => if c.recheckable { t.nx_verify_auto } else { t.nx_verify_you }.into(),
        State::StillPresent => t.nx_present.into(),
        State::Done => match c.case.closed_by {
            Some(ClosedBy::Check) => t.done_check.into(),
            _ => t.done_user.into(),
        },
    }
}

fn look(ink: &Ink, state: State) -> (Icon, Color) {
    match state.group() {
        Group::Closed => (Icon::Check, ink.success),
        Group::Waiting => (Icon::Mail, ink.accent),
        Group::YourTurn if matches!(state, State::Expired | State::Refused | State::StillPresent) => {
            (Icon::Warning, ink.danger)
        }
        Group::YourTurn => (Icon::Pencil, ink.warning),
    }
}

/// Pulsante principale della pratica, uno solo per stato.
fn main_button(t: &'static Text, c: &CaseRow) -> Option<(&'static str, Act)> {
    let id = c.case.id;
    let act = |a| Act::Send(Command::CaseAction(id, a));
    Some(match c.case.state {
        State::Todo if c.case.kind == CaseKind::Delete => (t.go_on, Act::Delete(c.case.site_key.clone())),
        State::Todo => (t.write_mail, Act::Compose(id)),
        State::InProgress => (t.did_it, act(Action::SaysDone)),
        State::Sent | State::Waiting => (t.they_did, act(Action::SaysDone)),
        State::Expired => (t.reminder, Act::Compose(id)),
        State::Refused | State::StillPresent if c.case.kind == CaseKind::Delete => {
            (t.retry, Act::Delete(c.case.site_key.clone()))
        }
        State::Refused | State::StillPresent => (t.retry, act(Action::Start)),
        State::ToVerify if c.recheckable => (t.check_now, Act::Send(Command::Recheck(id))),
        State::ToVerify => (t.confirm_gone, act(Action::ConfirmDone)),
        State::Done => return None,
    })
}

fn menu(ui: &mut Ui, t: &'static Text, c: &CaseRow, history: bool, acts: &mut Vec<Act>) {
    let id = c.case.id;
    let act = |a| Act::Send(Command::CaseAction(id, a));
    let state = c.case.state;
    let mut items: Vec<(Icon, &str, Act)> = Vec::new();
    if matches!(state, State::InProgress | State::Refused | State::StillPresent) {
        items.push((Icon::Mail, t.write_mail, Act::Compose(id)));
    }
    if state == State::InProgress && c.case.kind == CaseKind::Delete {
        items.push((Icon::Info, t.cannot, Act::Delete(c.case.site_key.clone())));
    }
    if matches!(state, State::Sent | State::Waiting | State::Expired) {
        if !c.case.data.extended {
            items.push((Icon::Calendar, t.more_time, act(Action::AskedMoreTime)));
        }
        items.push((Icon::Close, t.they_refused, act(Action::Refused)));
    }
    if !c.unsent.is_empty() {
        items.push((Icon::Mail, t.send_rest, Act::Compose(id)));
    }
    if state == State::ToVerify && c.recheckable {
        items.push((Icon::Check, t.confirm_gone, act(Action::ConfirmDone)));
    }
    if matches!(state, State::Expired | State::Refused) {
        items.push((Icon::Link, t.garante, Act::Open(GARANTE.into())));
    }
    items.push((Icon::Info, t.history, Act::History(id, !history)));
    items.push((Icon::Trash, t.discard, Act::Send(Command::DeleteCase(id))));
    let mut picked = None;
    let button = MenuButton::new(t.more).menu_width(250.0).show(ui, |ui| {
        for (n, (icon, label, _)) in items.iter().enumerate() {
            let mut item = MenuItem::new(label).icon(*icon);
            if *icon == Icon::Trash {
                item = item.destructive();
            }
            if ui.add(item).clicked() {
                picked = Some(n);
            }
        }
    });
    if let Some(n) = picked {
        acts.push(items.swap_remove(n).2);
        ui.ctx.set_popup(button.id, false);
    }
}

pub fn show(ui: &mut Ui, p: Page) {
    let Page { s, t, ink, view, acts } = p;
    page_title(ui, t.nav_cases, t.cases_sub);
    if s.cases.is_empty() {
        empty(ui, Icon::Layers, t.none_cases, t.none_cases_d);
        return;
    }
    let today = now();
    let groups: Vec<(&str, Group, Vec<&CaseRow>)> =
        [(t.your_turn, Group::YourTurn), (t.waiting, Group::Waiting), (t.closed, Group::Closed)]
            .into_iter()
            .map(|(title, g)| (title, g, s.cases.iter().filter(|c| c.case.state.group() == g).collect()))
            .filter(|(_, _, list): &(_, _, Vec<_>)| !list.is_empty())
            .collect();
    // In due colonne il primo gruppo sta a sinistra e gli altri a destra.
    let n = columns(ui).min(groups.len());
    ui.grid(n, GUTTER, |ui, column| {
        for (index, (title, group, list)) in groups.iter().enumerate() {
            if index.min(n - 1) != column {
                continue;
            }
            let group = *group;
            section(ui, &format!("{title} · {}", list.len()), |ui| {
                ui.spacing = 0.0;
                for (n, c) in list.iter().copied().enumerate() {
                    if n > 0 {
                        ui.separator();
                    }
                    let head = format!("{} · {}", c.name, kind_name(t, c.case.kind));
                    let mut detail = next_step(t, c);
                    if group != Group::Closed {
                        detail = format!("{} · {detail}", state_name(t, c.case.state));
                    }
                    if group == Group::Waiting {
                        detail.push_str(&format!(" {} {}", c.case.days_left(today), t.days_left));
                    }
                    let open = view.history == Some(c.case.id);
                    let main = main_button(t, c);
                    let more = ui.ctx.measure(t.more, 14.0, Weight::Semibold).x + 40.0;
                    let trailing = more
                        + main.as_ref().map_or(0.0, |m| ui.ctx.measure(m.0, 14.0, Weight::Semibold).x + 48.0);
                    row(
                        ui,
                        ("case", c.case.id),
                        Some(look(ink, c.case.state)),
                        &head,
                        &detail,
                        trailing,
                        |ui| {
                            if let Some((label, act)) = main
                                && ui.add(Button::new(label)).clicked()
                            {
                                acts.push(act);
                            }
                            menu(ui, t, c, open, acts);
                        },
                    );
                    if open {
                        ui.label(&next_step(t, c));
                        ui.space(4.0);
                        for (at, state) in &c.events {
                            ui.caption(&format!("{}   {}", date_text(*at), state_name(t, *state)));
                            ui.space(4.0);
                        }
                        ui.space(8.0);
                    }
                }
            });
        }
    });
}
