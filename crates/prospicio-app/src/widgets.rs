//! Elementi condivisi: titoli, righe, pulsanti e barra d'azione.

use std::hash::Hash;
use std::rc::Rc;

use rust_glass::prelude::*;
use rust_glass::text::TextLayout;

use crate::theme::{DANGER, PRIMARY};

pub const ROW: f32 = 58.0;

pub fn page_title(ui: &mut Ui, title: &str, subtitle: &str) {
    let c = ui.surface.text_color();
    ui.styled_text(title, TextStyle::new(30.0).weight(Weight::Bold), c);
    if !subtitle.is_empty() {
        ui.secondary(subtitle);
    }
    ui.space(6.0);
}

pub fn big_number(ui: &mut Ui, text: &str) {
    let c = ui.surface.text_color();
    ui.styled_text(text, TextStyle::new(44.0).weight(Weight::Bold), c);
}

pub fn primary(label: &str) -> Button<'_> {
    Button::new(label).tinted(Color::hex(PRIMARY))
}

/// Pulsante principale dentro una scheda: tinta piena, perché il vetro sopra il bianco la schiarisce.
pub struct Solid<'a> {
    pub label: &'a str,
    pub width: f32,
}

impl Widget for Solid<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let height = ui.ctx.theme.control_height;
        let r = ui.allocate_response(vec2(self.width, height), Sense::Click);
        let hover = ui.ctx.animate_bool(r.id, r.hovered, Tuning::SNAP);
        let text = ui.layout_text(self.label, &TextStyle::new(14.0).weight(Weight::Semibold));
        let base = Color::hex(PRIMARY);
        let mut p = ui.painter();
        p.fill(r.rect, Corner::Capsule, base.lerp(Color::BLACK, hover * 0.12));
        p.text_centered(r.rect, &text, Color::WHITE, 1.0);
        ui.focus_ring(r.id, r.rect, Corner::Capsule);
        if let Some(n) = ui.access(r.id, rust_glass::accessibility::Role::Button, r.rect) {
            n.label(self.label);
        }
        ui.ctx.focusable(r.id);
        r
    }
}

pub fn danger(label: &str) -> Button<'_> {
    Button::new(label).tinted(Color::hex(DANGER))
}

pub fn quiet(label: &str) -> Button<'_> {
    Button::new(label).plain().small()
}

/// Testo su una riga, tagliato con i puntini se non entra in `width`.
pub fn elide(ui: &mut Ui, text: &str, style: &TextStyle, width: f32) -> Rc<TextLayout> {
    let mut layout = ui.layout_text(text, style);
    let mut count = text.chars().count();
    while layout.size.x > width && count > 1 {
        count = ((count as f32 * width / layout.size.x) as usize).clamp(1, count - 1);
        let cut: String = text.chars().take(count).collect();
        layout = ui.layout_text(&format!("{}…", cut.trim_end()), style);
    }
    layout
}

/// Riga alta [`ROW`]: icona, titolo, dettaglio e comandi a destra nello spazio `trailing`.
pub fn row(
    ui: &mut Ui,
    key: impl Hash,
    icon: Option<(Icon, Color)>,
    title: &str,
    detail: &str,
    trailing: f32,
    controls: impl FnOnce(&mut Ui),
) -> Rect {
    let r = ui.allocate(vec2(ui.available_width(), ROW));
    let mut x = r.min.x;
    if let Some((icon, color)) = icon {
        let b = Rect::from_center_size(vec2(x + 15.0, r.center().y), vec2(30.0, 30.0));
        let mut p = ui.painter();
        p.fill(b, 9.0, color.alpha(0.16));
        p.icon(b.center(), 17.0, icon, color);
        x += 44.0;
    }
    let width = (r.max.x - trailing - 12.0 - x).max(40.0);
    let size = ui.ctx.theme.body_size;
    let head = elide(ui, title, &TextStyle::new(size).weight(Weight::Semibold), width);
    let sub = elide(ui, detail, &TextStyle::new(12.5), width);
    let (tc, sc) = (ui.surface.text_color(), ui.surface.secondary_color());
    let top = r.center().y - (head.size.y + if detail.is_empty() { 0.0 } else { sub.size.y + 2.0 }) * 0.5;
    let mut p = ui.painter();
    p.text(vec2(x, top), &head, tc);
    if !detail.is_empty() {
        p.text(vec2(x, top + head.size.y + 2.0), &sub, sc);
    }
    let area =
        Rect { min: vec2(r.max.x - trailing, r.center().y - 18.0), max: vec2(r.max.x, r.center().y + 18.0) };
    let from = ui.ctx.access_nodes().len();
    ui.in_rect(("row", key), area, |ui| {
        ui.spacing = 8.0;
        ui.horizontal_right(controls);
    });
    ui.ctx.access_label_since(from, title);
    r
}

pub fn toggle_row(
    ui: &mut Ui,
    key: impl Hash,
    icon: (Icon, Color),
    title: &str,
    detail: &str,
    on: &mut bool,
) -> bool {
    let mut changed = false;
    row(ui, key, Some(icon), title, detail, 64.0, |ui| changed = ui.add(Toggle::new(on)).changed());
    changed
}

/// Capsula flottante in basso, uguale in tutte le pagine che hanno un'azione principale.
pub fn action_bar(
    ctx: &mut Context,
    area: Rect,
    title: &str,
    detail: &str,
    buttons: f32,
    f: impl FnOnce(&mut Ui),
) {
    let w = (area.width() - 48.0).clamp(320.0, 620.0);
    let r = Rect::from_center_size(vec2(area.center().x, area.max.y - 52.0), vec2(w, 64.0));
    Panel::new("action-bar", r).corner(Corner::Capsule).padding(12.0).show(ctx, |ui| {
        ui.horizontal(|ui| {
            let width = (ui.available_width() - buttons - 24.0).max(80.0);
            ui.space(10.0);
            ui.vertical(width, |ui| {
                ui.spacing = 1.0;
                let (tc, sc) = (ui.surface.text_color(), ui.surface.secondary_color());
                let head = elide(ui, title, &TextStyle::new(14.0).weight(Weight::Semibold), width);
                let r = ui.allocate(vec2(width, head.size.y));
                ui.painter().text(r.min, &head, tc);
                let sub = elide(ui, detail, &TextStyle::new(12.0), width);
                let r = ui.allocate(vec2(width, sub.size.y));
                ui.painter().text(r.min, &sub, sc);
            });
            f(ui);
        });
    });
}

pub fn empty(ui: &mut Ui, icon: Icon, title: &str, detail: &str) {
    ui.card(|ui| {
        ui.space(10.0);
        ui.align = Align::Center;
        let r = ui.allocate(vec2(40.0, 40.0));
        let c = ui.surface.secondary_color();
        ui.painter().icon(r.center(), 32.0, icon, c);
        ui.strong(title);
        let style = TextStyle::new(ui.ctx.theme.body_size).align(TextAlign::Center);
        ui.styled_text(detail, style, c);
        ui.space(10.0);
    });
}
