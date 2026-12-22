//! Palette Ink di Lumen e sfondo. Unico punto, con `widgets.rs`, che conosce i dettagli di rust-glass.

use rust_glass::prelude::*;

pub struct Ink {
    pub window: Color,
    pub canvas: Color,
    pub accent: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
}

/// Tinta del pulsante principale in entrambi i temi: il testo bianco resta leggibile (5,0:1).
pub const PRIMARY: u32 = 0xC24700;
pub const DANGER: u32 = 0xC93029;

impl Ink {
    pub fn new(dark: bool) -> Self {
        if dark {
            Ink {
                window: Color::hex(0x0E0C0A),
                canvas: Color::hex(0x12100E),
                accent: Color::hex(0xEF8F51),
                success: Color::hex(0x6CBD7F),
                warning: Color::hex(0xE8B45E),
                danger: Color::hex(0xF17264),
            }
        } else {
            Ink {
                window: Color::hex(0xF1EEEA),
                canvas: Color::hex(0xFCFBF8),
                accent: Color::hex(PRIMARY),
                success: Color::hex(0x36884D),
                warning: Color::hex(0xC08000),
                danger: Color::hex(DANGER),
            }
        }
    }
}

pub fn apply(ctx: &mut Context, dark: bool) {
    ctx.theme.dark = dark;
    ctx.theme.accent = Ink::new(dark).accent;
    ctx.theme.glass_tint = 0.3;
    ctx.theme.body_size = 14.0;
}

/// Il vetro ha bisogno di qualcosa dietro: due aloni caldi su carta.
pub fn wallpaper(ctx: &mut Context, dark: bool) {
    let ink = Ink::new(dark);
    let s = ctx.screen;
    let glow = if dark { 0.22 } else { 0.16 };
    let near = Rect::from_center_size(
        vec2(s.min.x + s.width() * 0.22, s.min.y + s.height() * 0.18),
        vec2(460.0, 460.0),
    );
    let far = Rect::from_center_size(
        vec2(s.min.x + s.width() * 0.85, s.min.y + s.height() * 0.88),
        vec2(520.0, 520.0),
    );
    let mut p = ctx.background();
    p.gradient(s.expand(64.0), 0.0, ink.window, ink.canvas, vec2(1.0, 1.0));
    p.shadow(near, Corner::Capsule, 220.0, ink.accent.alpha(glow));
    p.shadow(far, Corner::Capsule, 240.0, ink.warning.alpha(glow));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: u32, b: u32) -> f64 {
        let lum = |hex: u32| {
            let channel = |shift: u32| {
                let c = f64::from((hex >> shift) & 255) / 255.0;
                if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
        };
        let (a, b) = (lum(a) + 0.05, lum(b) + 0.05);
        a.max(b) / a.min(b)
    }

    #[test]
    fn readable_colors() {
        for fill in [PRIMARY, DANGER] {
            assert!(contrast(0xFFFFFF, fill) >= 4.5, "testo bianco su {fill:06X}");
        }
        for (dark, card) in [(false, 0xFFFFFF), (true, 0x212121)] {
            let accent = Ink::new(dark).accent.to_hex();
            assert!(contrast(accent, card) >= 4.5, "collegamenti, scuro = {dark}");
        }
    }
}
