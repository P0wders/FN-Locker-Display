//! Look and feel: the Fortnite Porting–style palette, fonts and icon glyphs.

use eframe::egui::{self, Color32, FontFamily, FontId, Rounding, Stroke};
use std::sync::atomic::{AtomicU32, Ordering};

// ---------------------------------------------------------------------------
// Palette (values follow Fortnite Porting's dark theme)
// ---------------------------------------------------------------------------

/// Window background (title bar, app sidebar).
pub const WIN: Color32 = Color32::from_rgb(14, 14, 14);
/// The big content area to the right of the app sidebar.
pub const CONTENT: Color32 = Color32::from_rgb(10, 10, 10);
pub const CONTENT_BORDER: Color32 = Color32::from_rgb(33, 33, 33);
/// Cards.
pub const CARD_TOP: Color32 = Color32::from_rgb(26, 27, 30);
pub const BTN: Color32 = Color32::from_rgb(30, 31, 33);
pub const BTN_HOVER: Color32 = Color32::from_rgb(39, 41, 43);
pub const BTN_PRESS: Color32 = Color32::from_rgb(37, 38, 41);
pub const BTN_BORDER: Color32 = Color32::from_rgb(39, 40, 42);
pub const BTN_SELECTED: Color32 = Color32::from_rgb(39, 40, 43);
pub const LAYER2: Color32 = Color32::from_rgb(43, 44, 46);
pub const SEP: Color32 = Color32::from_rgb(33, 33, 35);
pub const TEXT: Color32 = Color32::from_rgb(230, 230, 230);
pub const TEXT2: Color32 = Color32::from_rgb(174, 175, 179);
pub const TEXT3: Color32 = Color32::from_rgb(108, 109, 114);
pub const DANGER: Color32 = Color32::from_rgb(196, 43, 43);
pub const OK: Color32 = Color32::from_rgb(120, 210, 130);
/// Error text (readable on the dark cards, unlike `DANGER`).
pub const DANGER_TEXT: Color32 = Color32::from_rgb(240, 110, 110);
pub const FAV: Color32 = Color32::from_rgb(255, 92, 138);

/// Accent presets (Fortnite Porting ships similar ones).
pub const ACCENTS: &[(&str, [u8; 3])] = &[
    ("Amethyst", [149, 59, 248]),
    ("Ocean", [52, 132, 240]),
    ("Rose", [236, 72, 132]),
    ("Emerald", [34, 177, 110]),
    ("Amber", [236, 150, 32]),
];

static ACCENT_RGB: AtomicU32 = AtomicU32::new(0x953bf8);

pub fn set_accent(rgb: [u8; 3]) {
    ACCENT_RGB.store(u32::from_be_bytes([0, rgb[0], rgb[1], rgb[2]]), Ordering::Relaxed);
}

pub fn accent() -> Color32 {
    let [_, r, g, b] = ACCENT_RGB.load(Ordering::Relaxed).to_be_bytes();
    Color32::from_rgb(r, g, b)
}

/// A lighter accent, used for borders of accent-filled buttons.
pub fn accent_light() -> Color32 {
    lerp_c(accent(), Color32::WHITE, 0.18)
}

// ---------------------------------------------------------------------------
// Colour helpers
// ---------------------------------------------------------------------------

/// White at `alpha`/255 opacity, for faint borders and highlights.
///
/// Use this, not `Color32::from_white_alpha` / `from_rgba_unmultiplied`: in
/// egui 0.29 those premultiply in linear light and store the result
/// gamma-encoded, so a 9/255 white becomes (52, 52, 52, 9) and a hairline
/// border meant to be barely visible shows up as a light grey/white line.
/// Built premultiplied directly, it adds exactly `alpha` to what's beneath.
pub fn white_a(alpha: u8) -> Color32 {
    Color32::from_rgba_premultiplied(alpha, alpha, alpha, alpha)
}

/// An egui image from straight (unpremultiplied) RGBA bytes, premultiplied
/// in gamma space, which is how egui blends.
///
/// Use this, not `ColorImage::from_rgba_unmultiplied`: in egui 0.29 that
/// premultiplies in linear light and stores the result gamma-encoded, so
/// every semi-transparent pixel draws far too bright (50 % white over black
/// shows as 188 instead of 128). Icons with soft shading or glow, emotes
/// especially, then look blown out and over-saturated.
pub fn color_image(size: [usize; 2], rgba: &[u8]) -> egui::ColorImage {
    let pixels = rgba
        .chunks_exact(4)
        .map(|p| {
            let a = p[3] as u32;
            let m = |c: u8| ((c as u32 * a + 127) / 255) as u8;
            Color32::from_rgba_premultiplied(m(p[0]), m(p[1]), m(p[2]), p[3])
        })
        .collect();
    egui::ColorImage { size, pixels }
}

pub fn tint(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

pub fn shade(c: Color32, k: f32) -> Color32 {
    let f = |x: u8| (x as f32 * k).clamp(0.0, 255.0) as u8;
    Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()))
}

pub fn lerp_c(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()), f(a.a(), b.a()))
}

// ---------------------------------------------------------------------------
// Fonts
// ---------------------------------------------------------------------------

pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

/// Inter (UI text, three weights), Anton (display) and the Lucide icon font
/// as a fallback in every family, so icon glyphs can be mixed into any text.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let data: [(&str, &'static [u8]); 5] = [
        ("inter", include_bytes!("../assets/Inter-Regular.otf")),
        ("inter-semibold", include_bytes!("../assets/Inter-SemiBold.otf")),
        ("inter-bold", include_bytes!("../assets/Inter-Bold.otf")),
        ("anton", include_bytes!("../assets/Anton-Regular.ttf")),
        ("lucide", include_bytes!("../assets/lucide.ttf")),
    ];
    for (k, b) in data {
        fonts.font_data.insert(k.to_owned(), egui::FontData::from_static(b));
    }
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "inter".to_owned());
    for (fam, face) in [("semibold", "inter-semibold"), ("bold", "inter-bold"), ("display", "anton")] {
        fonts.families.insert(
            FontFamily::Name(fam.into()),
            vec![face.to_owned(), "inter".to_owned()],
        );
    }
    for fam in [
        FontFamily::Proportional,
        FontFamily::Monospace,
        FontFamily::Name("semibold".into()),
        FontFamily::Name("bold".into()),
        FontFamily::Name("display".into()),
    ] {
        fonts.families.entry(fam).or_default().push("lucide".to_owned());
    }
    ctx.set_fonts(fonts);
}

pub fn install_visuals(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = WIN;
    v.window_fill = CARD_TOP;
    v.window_stroke = Stroke::new(1.0_f32, BTN_BORDER);
    v.window_rounding = Rounding::same(12.0);
    v.menu_rounding = Rounding::same(10.0);
    v.extreme_bg_color = BTN;
    v.faint_bg_color = CARD_TOP;
    v.override_text_color = Some(TEXT);
    v.hyperlink_color = accent_light();
    v.selection.bg_fill = tint(accent(), 150);
    v.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    v.popup_shadow = egui::epaint::Shadow {
        offset: egui::vec2(0.0, 8.0),
        blur: 24.0,
        spread: 0.0,
        color: Color32::from_black_alpha(140),
    };
    let w = &mut v.widgets;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, SEP);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT2);
    w.inactive.weak_bg_fill = BTN;
    w.inactive.bg_fill = LAYER2;
    w.inactive.bg_stroke = Stroke::new(1.0_f32, BTN_BORDER);
    w.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    w.hovered.weak_bg_fill = BTN_HOVER;
    w.hovered.bg_fill = Color32::from_rgb(63, 65, 68);
    w.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(52, 53, 56));
    w.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    w.active.weak_bg_fill = BTN_PRESS;
    w.active.bg_fill = Color32::from_rgb(53, 54, 57);
    w.active.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(60, 61, 64));
    w.open.weak_bg_fill = BTN_SELECTED;
    for s in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        s.rounding = Rounding::same(8.0);
        s.expansion = 0.0;
    }
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.button_padding = egui::vec2(12.0, 7.0);
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.interact_size.y = 30.0;
        s.spacing.combo_height = 320.0;
        s.text_styles.insert(egui::TextStyle::Body, regular(14.0));
        s.text_styles.insert(egui::TextStyle::Button, regular(13.5));
        s.text_styles.insert(egui::TextStyle::Small, regular(12.0));
        s.text_styles.insert(egui::TextStyle::Monospace, FontId::monospace(12.5));
    });
}

// ---------------------------------------------------------------------------
// Lucide icons (https://lucide.dev, ISC license, see assets/LUCIDE-LICENSE.txt),
// drawn as glyphs from the bundled assets/lucide.ttf.
// ---------------------------------------------------------------------------

pub const I_HOME: &str = "\u{e0f5}";
pub const I_GRID: &str = "\u{e0ff}";
pub const I_LIST: &str = "\u{e106}";
pub const I_SEASONS: &str = "\u{e304}";
pub const I_HEART: &str = "\u{e0f2}";
pub const I_IMAGES: &str = "\u{e5c4}";
pub const I_IMAGE: &str = "\u{e0f6}";
pub const I_SETTINGS: &str = "\u{e154}";
pub const I_MIN: &str = "\u{e11c}";
pub const I_MAX: &str = "\u{e167}";
pub const I_CLOSE: &str = "\u{e1b2}";
pub const I_DICE: &str = "\u{e2c5}";
pub const I_SORT_ASC: &str = "\u{e04c}";
pub const I_SORT_DESC: &str = "\u{e047}";
pub const I_SORT: &str = "\u{e044}";
pub const I_FILTER: &str = "\u{e0dc}";
pub const I_SEARCH: &str = "\u{e151}";
pub const I_REGEX: &str = "\u{e1fc}";
pub const I_COPY: &str = "\u{e09e}";
pub const I_OPEN: &str = "\u{e0b9}";
pub const I_CHEVRON_DOWN: &str = "\u{e06d}";
pub const I_CHEVRON_RIGHT: &str = "\u{e06f}";
pub const I_SAVE: &str = "\u{e14d}";
pub const I_FOLDER: &str = "\u{e247}";
pub const I_FOLDER_DOWN: &str = "\u{e332}";
pub const I_ZOOM_IN: &str = "\u{e1b6}";
pub const I_ZOOM_OUT: &str = "\u{e1b7}";
pub const I_FIT: &str = "\u{e257}";
pub const I_REFRESH: &str = "\u{e145}";
pub const I_BOX: &str = "\u{e061}";
pub const I_STAR: &str = "\u{e176}";
pub const I_FLAME: &str = "\u{e0d2}";
pub const I_CAL_PLUS: &str = "\u{e2bc}";
pub const I_EYE: &str = "\u{e0ba}";
pub const I_EYE_OFF: &str = "\u{e0bb}";
pub const I_CHECK: &str = "\u{e06c}";
pub const I_EMPTY: &str = "\u{e129}";

/// Icon for a cosmetic type key.
pub fn type_icon(key: &str) -> &'static str {
    match key {
        "outfit" => "\u{e1ca}",        // shirt
        "backpack" => "\u{e2c8}",      // backpack
        "pickaxe" => "\u{e5c6}",       // pickaxe
        "glider" => "\u{e1de}",        // plane
        "emote" => "\u{e21e}",         // person-standing
        "contrail" => "\u{e412}",      // sparkles
        "wrap" => "\u{e2e7}",          // paintbrush
        "loadingscreen" => "\u{e0f6}", // image
        "music" => "\u{e34c}",         // music-4
        "spray" => "\u{e495}",         // spray-can
        "emoji" => "\u{e302}",         // sticker
        "toy" => "\u{e347}",           // toy-brick
        "petcarrier" | "pet" => "\u{e4f5}", // paw-print
        _ => "\u{e061}",               // box
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn color_image_premultiplies_in_gamma_space() {
        // 50 % white must add ~128 over black (egui 0.29's own conversion gives 188).
        let img = super::color_image([3, 1], &[255, 255, 255, 128, 200, 100, 50, 255, 9, 9, 9, 0]);
        assert_eq!(img.pixels[0].to_array(), [128, 128, 128, 128]);
        assert_eq!(img.pixels[1].to_array(), [200, 100, 50, 255]);
        assert_eq!(img.pixels[2].to_array(), [0, 0, 0, 0]);
    }
}
