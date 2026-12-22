use prospicio_core::domain::safe_https;
use prospicio_core::engine::Command;
use prospicio_core::sources::web::{
    ENGINES, GOOGLE_REMOVAL, GOOGLE_RESULTS_ABOUT_YOU, OPPOSITION_REGISTER, searches,
};
use rust_glass::prelude::*;

use super::Page;
use crate::app::Act;
use crate::widgets::{ROW, Solid, page_title, quiet, row};

pub fn show(ui: &mut Ui, p: Page) {
    let Page { s, t, ink, view, acts } = p;
    page_title(ui, t.nav_web, t.web_sub);

    section(ui, t.page_title, |ui| {
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 130.0).max(120.0);
            ui.add(TextEdit::new(&mut view.page_url).hint(t.page_hint).icon(Icon::Link).width(width));
            if ui.add(Solid { label: t.page_add, width: 120.0 }).clicked() {
                if safe_https(&view.page_url).is_some() {
                    acts.push(Act::Send(Command::AddPage(std::mem::take(&mut view.page_url))));
                } else {
                    acts.push(Act::Toast(Icon::Warning, t.page_bad.into()));
                }
            }
        });
    });

    section(ui, t.web_searches, |ui| {
        let names: Vec<&str> = ENGINES.iter().map(|e| e.0).collect();
        ui.horizontal(|ui| {
            ui.secondary(t.web_with);
            ui.add(Segmented::new(&mut view.engine, &names).fit());
        });
        let list = searches(&s.identities, view.engine);
        if list.is_empty() {
            ui.secondary(t.none_web);
            return;
        }
        ui.spacing = 0.0;
        let height = (list.len() as f32 * ROW).min(ROW * 5.5);
        ScrollArea::new().id("searches").height(height).fade(10.0, 18.0).show_rows(
            ui,
            ROW,
            list.len(),
            |ui, range| {
                for q in &list[range] {
                    row(ui, ("q", &q.query), Some((Icon::Search, ink.accent)), &q.query, "", 90.0, |ui| {
                        if ui.add(quiet(t.open)).clicked() {
                            acts.push(Act::OpenSearch(q.url.clone()));
                        }
                    });
                }
            },
        );
    });

    section(ui, t.tools, |ui| {
        ui.spacing = 0.0;
        for (n, (title, detail, url)) in [
            (t.tool_google, t.tool_google_d, GOOGLE_RESULTS_ABOUT_YOU),
            (t.tool_removal, t.tool_removal_d, GOOGLE_REMOVAL),
            (t.tool_register, t.tool_register_d, OPPOSITION_REGISTER),
        ]
        .into_iter()
        .enumerate()
        {
            if n > 0 {
                ui.separator();
            }
            row(ui, url, Some((Icon::Link, ink.accent)), title, detail, 90.0, |ui| {
                if ui.add(quiet(t.open)).clicked() {
                    acts.push(Act::Open(url.into()));
                }
            });
        }
    });

    if !s.manual.is_empty() {
        section(ui, t.manual_sites, |ui| {
            ui.secondary(t.manual_d);
            ui.spacing = 0.0;
            let area = ScrollArea::new().id("manual").height(ROW * 4.5).fade(10.0, 18.0);
            area.show_rows(ui, ROW, s.manual.len(), |ui, range| {
                for m in &s.manual[range] {
                    row(ui, ("m", &m.query), None, &m.query, "", 90.0, |ui| {
                        if ui.add(quiet(t.open)).clicked() {
                            acts.push(Act::OpenSearch(m.url.clone()));
                        }
                    });
                }
            });
        });
    }
}
