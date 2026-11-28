//! Reusable Porting-style widgets and painting helpers.

use crate::data::{rarity_color, rarity_label, Item};
use crate::theme::*;
use eframe::egui::{
    self, pos2, vec2, Color32, FontId, Galley, Margin, Pos2, Rect, Response, Rounding, Sense,
    Stroke, Ui, Vec2,
};
use std::collections::HashMap;
use std::sync::Arc;

// ---------------------------------------------------------------------------
// Icon memory: egui keeps every image it has ever shown (file bytes, decoded
// pixels and a GPU texture). We note when each icon was last on screen and
// release the ones that haven't been seen for a while; scrolling back simply
// reloads them.
// ---------------------------------------------------------------------------

const ICON_KEEP_SECS: f64 = 30.0;
const ICON_SWEEP_SECS: f64 = 5.0;

thread_local! {
    static ICON_SEEN: std::cell::RefCell<HashMap<String, f64>> = std::cell::RefCell::default();
    static RARITY_TEX: std::cell::RefCell<HashMap<String, egui::TextureHandle>> =
        std::cell::RefCell::default();
}

pub fn mark_seen(ctx: &egui::Context, uri: &str) {
    let now = ctx.input(|i| i.time);
    ICON_SEEN.with(|m| {
        let mut m = m.borrow_mut();
        match m.get_mut(uri) {
            Some(t) => *t = now,
            None => {
                m.insert(uri.to_owned(), now);
            }
        }
    });
}

/// Every few seconds, forget icons that have been off screen for a while.
pub fn sweep_icons(ctx: &egui::Context) {
    let now = ctx.input(|i| i.time);
    let due = ctx.data_mut(|d| {
        let last = d.get_temp_mut_or_default::<f64>(egui::Id::new("icon_sweep_last"));
        if now - *last >= ICON_SWEEP_SECS {
            *last = now;
            true
        } else {
            false
        }
    });
    let (stale, any_left) = if due {
        ICON_SEEN.with(|m| {
            let mut m = m.borrow_mut();
            let stale: Vec<String> = m
                .iter()
                .filter(|(_, t)| now - **t > ICON_KEEP_SECS)
                .map(|(k, _)| k.clone())
                .collect();
            for k in &stale {
                m.remove(k);
            }
            (stale, !m.is_empty())
        })
    } else {
        (Vec::new(), ICON_SEEN.with(|m| !m.borrow().is_empty()))
    };
    for uri in stale {
        ctx.forget_image(&uri);
    }
    if any_left {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(ICON_SWEEP_SECS));
    }
}

// ---------------------------------------------------------------------------
// Rarity backgrounds and icons
// ---------------------------------------------------------------------------

/// The in-game rarity backdrop: a radial gradient, bright in the middle and
/// dark at the edges. Also used by the export renderer.
pub fn rarity_gradient_px(c: Color32, x: f32, y: f32) -> [u8; 3] {
    // x, y in 0..1; centre slightly above the middle.
    let (dx, dy) = (x - 0.5, y - 0.42);
    let d = (dx * dx + dy * dy).sqrt() / 0.76;
    let light = lerp_c(c, Color32::WHITE, 0.15);
    let dark = shade(c, 0.45);
    let col = if d < 0.38 {
        lerp_c(light, c, d / 0.38)
    } else {
        lerp_c(c, dark, ((d - 0.38) / 0.62).min(1.0))
    };
    [col.r(), col.g(), col.b()]
}

fn rarity_texture(ctx: &egui::Context, rarity: &str) -> egui::TextureHandle {
    RARITY_TEX.with(|m| {
        m.borrow_mut()
            .entry(rarity.to_string())
            .or_insert_with(|| {
                const N: usize = 96;
                let c = rarity_color(rarity);
                let mut px = Vec::with_capacity(N * N);
                for y in 0..N {
                    for x in 0..N {
                        let [r, g, b] = rarity_gradient_px(c, (x as f32 + 0.5) / N as f32, (y as f32 + 0.5) / N as f32);
                        px.push(Color32::from_rgb(r, g, b));
                    }
                }
                ctx.load_texture(
                    format!("rarity-{rarity}"),
                    egui::ColorImage { size: [N, N], pixels: px },
                    egui::TextureOptions::LINEAR,
                )
            })
            .clone()
    })
}

/// UV rect that crops a square image to cover `size` (like CSS object-fit: cover).
pub fn cover_uv(size: Vec2) -> Rect {
    let ar = size.x / size.y.max(1.0);
    if ar < 1.0 {
        let m = (1.0 - ar) / 2.0;
        Rect::from_min_max(pos2(m, 0.0), pos2(1.0 - m, 1.0))
    } else {
        let m = (1.0 - 1.0 / ar) / 2.0;
        Rect::from_min_max(pos2(0.0, m), pos2(1.0, 1.0 - m))
    }
}

pub fn paint_rarity(ui: &Ui, rect: Rect, rarity: &str, rounding: Rounding) {
    let tex = rarity_texture(ui.ctx(), rarity);
    ui.painter().add(
        textured_rect(rect, rounding, Color32::WHITE, tex.id(), cover_uv(rect.size())),
    );
}

/// Paint a (square) icon URL into `rect`, cropped to cover it.
pub fn paint_icon(ui: &mut Ui, rect: Rect, url: &str, rounding: Rounding, tint: Color32) {
    mark_seen(ui.ctx(), url);
    egui::Image::new(url)
        .uv(cover_uv(rect.size()))
        .rounding(rounding)
        .tint(tint)
        .show_loading_spinner(false)
        .paint_at(ui, rect);
}

/// Rarity background + icon, the building block of every item picture.
pub fn item_picture(ui: &mut Ui, rect: Rect, it: &Item, big: bool, rounding: Rounding) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    paint_rarity(ui, rect, &it.rarity, rounding);
    let url = if big { it.big_url() } else { it.small_url() };
    if let Some(u) = url {
        paint_icon(ui, rect, u, rounding, Color32::WHITE);
    }
}


/// Rounded rectangle filled with a texture (egui 0.29 has no builder for it).
pub fn textured_rect(rect: Rect, rounding: Rounding, tint: Color32, tex: egui::TextureId, uv: Rect) -> egui::Shape {
    let mut s = egui::epaint::RectShape::filled(rect, rounding, tint);
    s.fill_texture_id = tex;
    s.uv = uv;
    egui::Shape::Rect(s)
}

// ---------------------------------------------------------------------------
// Text
// ---------------------------------------------------------------------------

/// Single-line text cut with "…" to fit `max_w`.
pub fn galley_trunc(ui: &Ui, text: &str, font: FontId, color: Color32, max_w: f32) -> Arc<Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping {
        max_width: max_w.max(1.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    ui.fonts(|f| f.layout_job(job))
}

pub fn text_width(ui: &Ui, text: &str, font: FontId) -> f32 {
    ui.fonts(|f| f.layout_no_wrap(text.to_owned(), font, Color32::WHITE).size().x)
}

/// `text` shortened from the left ("…\Downloads\cosmetics.json") to fit
/// `max_w`, so the end of a long path stays readable.
pub fn trim_left(ui: &Ui, text: &str, font: FontId, max_w: f32) -> String {
    if text_width(ui, text, font.clone()) <= max_w {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let with_dots = |from: usize| -> String { std::iter::once('…').chain(chars[from..].iter().copied()).collect() };
    // Smallest number of leading characters to drop so the rest fits.
    let (mut lo, mut hi) = (1, chars.len());
    while lo < hi {
        let mid = (lo + hi) / 2;
        if text_width(ui, &with_dots(mid), font.clone()) <= max_w {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    with_dots(lo)
}

pub fn label(ui: &mut Ui, text: impl Into<String>, font: FontId, color: Color32) -> Response {
    ui.add(egui::Label::new(egui::RichText::new(text).font(font).color(color)).selectable(false))
}

// ---------------------------------------------------------------------------
// Cards and buttons
// ---------------------------------------------------------------------------

pub fn card() -> egui::Frame {
    egui::Frame::none()
        .fill(CARD_TOP)
        .rounding(Rounding::same(12.0))
        .stroke(Stroke::new(1.0_f32, white_a(9)))
}

pub fn paint_card(ui: &Ui, rect: Rect, rounding: f32) {
    let p = ui.painter();
    p.rect_filled(rect, Rounding::same(rounding), CARD_TOP);
    p.rect_stroke(rect, Rounding::same(rounding), Stroke::new(1.0_f32, white_a(9)));
}

#[derive(Clone, Copy, PartialEq)]
pub enum BtnKind {
    Normal,
    Accent,
    /// Normal, but drawn as pressed/selected.
    On,
}

pub struct Btn<'a> {
    icon: Option<&'a str>,
    text: Option<&'a str>,
    trailing: Option<String>,
    kind: BtnKind,
    size: Option<Vec2>,
    height: f32,
    enabled: bool,
    font: FontId,
}

impl<'a> Btn<'a> {
    pub fn new(icon: Option<&'a str>, text: Option<&'a str>) -> Self {
        Self {
            icon,
            text,
            trailing: None,
            kind: BtnKind::Normal,
            size: None,
            height: 34.0,
            enabled: true,
            font: regular(13.5),
        }
    }
    pub fn icon(icon: &'a str) -> Self {
        Self::new(Some(icon), None)
    }
    pub fn text(icon: &'a str, text: &'a str) -> Self {
        Self::new(Some(icon), Some(text))
    }
    pub fn kind(mut self, k: BtnKind) -> Self {
        self.kind = k;
        self
    }
    pub fn accent(self) -> Self {
        self.kind(BtnKind::Accent)
    }
    pub fn on(self, on: bool) -> Self {
        if on {
            self.kind(BtnKind::On)
        } else {
            self
        }
    }
    pub fn size(mut self, s: Vec2) -> Self {
        self.height = s.y;
        self.size = Some(s);
        self
    }
    pub fn height(mut self, h: f32) -> Self {
        self.height = h;
        self
    }
    pub fn trailing(mut self, t: impl Into<String>) -> Self {
        self.trailing = Some(t.into());
        self
    }
    pub fn enabled(mut self, e: bool) -> Self {
        self.enabled = e;
        self
    }
    pub fn font(mut self, f: FontId) -> Self {
        self.font = f;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let font = if self.kind == BtnKind::Accent { semibold(self.font.size) } else { self.font.clone() };
        let icon_font = regular(16.5);
        let gap = 8.0;
        let iw = self.icon.map_or(0.0, |i| text_width(ui, i, icon_font.clone()));
        let tw = self.text.map_or(0.0, |t| text_width(ui, t, font.clone()));
        let trw = self.trailing.as_deref().map_or(0.0, |t| text_width(ui, t, regular(12.5)) + gap);
        let content = iw + tw + trw + if self.icon.is_some() && self.text.is_some() { gap } else { 0.0 };
        let size = self.size.unwrap_or_else(|| {
            if self.text.is_none() && self.trailing.is_none() {
                Vec2::splat(self.height)
            } else {
                vec2(content + 26.0, self.height)
            }
        });
        let sense = if self.enabled { Sense::click() } else { Sense::hover() };
        let (rect, resp) = ui.allocate_exact_size(size, sense);
        if !ui.is_rect_visible(rect) {
            return resp;
        }
        let hov = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered() && self.enabled, 0.083);
        let down = resp.is_pointer_button_down_on();
        let (fill, stroke) = match self.kind {
            BtnKind::Accent => (
                if down { shade(accent(), 0.9) } else { lerp_c(accent(), accent_light(), hov * 0.5) },
                accent_light(),
            ),
            BtnKind::On => (lerp_c(BTN_SELECTED, BTN_HOVER, hov), Color32::from_rgb(52, 53, 56)),
            BtnKind::Normal => (
                if down { BTN_PRESS } else { lerp_c(BTN, BTN_HOVER, hov) },
                BTN_BORDER,
            ),
        };
        let p = ui.painter();
        let rnd = Rounding::same(8.0);
        p.rect_filled(rect, rnd, fill);
        p.rect_stroke(rect.shrink(0.5), rnd, Stroke::new(1.0_f32, stroke));
        if self.kind == BtnKind::Accent {
            // Porting's inset highlight along the top edge.
            p.hline(
                rect.x_range().shrink(6.0),
                rect.top() + 1.5,
                Stroke::new(1.0_f32, white_a(40)),
            );
        }
        let col = if !self.enabled {
            TEXT3
        } else if self.kind == BtnKind::Accent {
            Color32::WHITE
        } else {
            TEXT
        };
        let icol = if self.kind == BtnKind::Accent || !self.enabled { col } else { lerp_c(TEXT2, TEXT, hov) };
        let mut x = if self.trailing.is_some() && self.size.is_some() {
            rect.left() + 12.0
        } else {
            rect.center().x - content / 2.0
        };
        let cy = rect.center().y;
        if let Some(i) = self.icon {
            p.text(pos2(x, cy), egui::Align2::LEFT_CENTER, i, icon_font, icol);
            x += iw + gap;
        }
        if let Some(t) = self.text {
            let max_w = rect.right() - x - trw - 10.0;
            let g = galley_trunc(ui, t, font, col, max_w);
            let gy = cy - g.size().y / 2.0;
            ui.painter().galley(pos2(x, gy), g, col);
        }
        if let Some(t) = &self.trailing {
            ui.painter().text(
                pos2(rect.right() - 12.0, cy),
                egui::Align2::RIGHT_CENTER,
                t,
                regular(12.5),
                TEXT2,
            );
        }
        if self.enabled {
            resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        } else {
            resp
        }
    }
}

/// iOS-style switch, drawn in the accent colour when on.
pub fn switch(ui: &mut Ui, on: &mut bool) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(40.0, 22.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.12);
    let p = ui.painter();
    p.rect_filled(rect, Rounding::same(11.0), lerp_c(LAYER2, accent(), t));
    let x = egui::lerp(rect.left() + 11.0..=rect.right() - 11.0, t);
    p.circle_filled(pos2(x, rect.center().y), 8.0, lerp_c(Color32::from_gray(170), Color32::WHITE, t));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A label on the left and a switch on the right, full width.
pub fn switch_row(ui: &mut Ui, text: &str, on: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.set_min_height(32.0);
        label(ui, text, regular(14.0), TEXT);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            changed = switch(ui, on).changed();
        });
    });
    changed
}

/// Small grey section caption ("General", "Library", …).
pub fn caption(ui: &mut Ui, text: &str) {
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        label(ui, text, semibold(12.5), TEXT3);
    });
    ui.add_space(2.0);
}

/// App/category sidebar entry. Unselected entries are drawn at half opacity
/// like Fortnite Porting; the selected one sits on a raised button.
pub fn side_item(ui: &mut Ui, selected: bool, icon: &str, text: &str, count: Option<usize>) -> Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 36.0), Sense::click());
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let hov = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.083);
    let sel = ui.ctx().animate_bool_with_time(resp.id.with("s"), selected, 0.12);
    let p = ui.painter();
    let bg = (hov * 0.7).max(sel);
    if bg > 0.01 {
        let fill = lerp_c(BTN, BTN_HOVER, hov * (1.0 - sel) + hov * sel * 0.5);
        p.rect_filled(rect, Rounding::same(8.0), tint(fill, (bg * 255.0) as u8));
        if sel > 0.01 {
            p.rect_stroke(
                rect.shrink(0.5),
                Rounding::same(8.0),
                Stroke::new(1.0_f32, white_a((14.0 * sel) as u8)),
            );
            let bar = Rect::from_center_size(pos2(rect.left() + 1.5, rect.center().y), vec2(3.0, 16.0 * sel));
            p.rect_filled(bar, Rounding::same(2.0), accent());
        }
    }
    let a = 0.55 + 0.45 * hov.max(sel);
    let col = tint(TEXT, (a * 255.0) as u8);
    p.text(pos2(rect.left() + 14.0, rect.center().y), egui::Align2::LEFT_CENTER, icon, regular(17.0), col);
    let max_w = rect.width() - 44.0 - if count.is_some() { 44.0 } else { 0.0 };
    let g = galley_trunc(ui, text, regular(14.0), col, max_w);
    let gy = rect.center().y - g.size().y / 2.0;
    ui.painter().galley(pos2(rect.left() + 42.0, gy), g, col);
    if let Some(n) = count {
        ui.painter().text(
            pos2(rect.right() - 12.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            crate::data::thousands(n),
            regular(12.0),
            if selected { TEXT2 } else { TEXT3 },
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

// ---------------------------------------------------------------------------
// Locker tile (portrait, 64:80 like Fortnite Porting)
// ---------------------------------------------------------------------------

pub const TILE_W: f32 = 96.0;
pub const TILE_H: f32 = 120.0;

pub struct TileResp {
    pub clicked: bool,
    pub double_clicked: bool,
    pub secondary: bool,
}

/// Tile with rarity background, icon, optional name below and a favourite
/// heart. Selected tiles sit on an accent plate.
pub fn draw_tile(ui: &mut Ui, it: &Item, w: f32, show_name: bool, selected: bool, fav: bool) -> TileResp {
    let img_h = w * TILE_H / TILE_W;
    let h = img_h + 8.0 + if show_name { 20.0 } else { 0.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(w + 8.0, h), Sense::click());
    let out = TileResp {
        clicked: resp.clicked(),
        double_clicked: resp.double_clicked(),
        secondary: resp.secondary_clicked(),
    };
    if !ui.is_rect_visible(rect) {
        return out;
    }
    let id = egui::Id::new(("tile", it.template_id.as_str()));
    let hov = ui.ctx().animate_bool_with_time(id.with("h"), resp.hovered(), 0.1);
    let sel = ui.ctx().animate_bool_with_time(id.with("s"), selected, 0.12);
    let p = ui.painter();
    if sel > 0.01 || hov > 0.01 {
        let fill = lerp_c(tint(BTN_HOVER, (hov * 255.0) as u8), accent(), sel);
        p.rect_filled(rect, Rounding::same(12.0), fill);
    }
    let img = Rect::from_min_size(rect.min + vec2(4.0, 4.0), vec2(w, img_h));
    item_picture(ui, img, it, false, Rounding::same(8.0));
    if fav {
        let c = img.right_top() + vec2(-12.0, 12.0);
        ui.painter().text(c + vec2(0.0, 1.0), egui::Align2::CENTER_CENTER, I_HEART, regular(15.0), Color32::from_black_alpha(120));
        ui.painter().text(c, egui::Align2::CENTER_CENTER, I_HEART, regular(14.0), FAV);
    }
    if show_name {
        let col = if sel > 0.5 { Color32::WHITE } else { TEXT };
        let g = galley_trunc(ui, &it.name, regular(12.0), col, w - 4.0);
        let pos = pos2(img.center().x - g.size().x / 2.0, img.bottom() + 4.0);
        ui.painter().galley(pos, g, col);
    }
    let mut tip = format!("{}\n{}", it.name, rarity_label(&it.rarity));
    if !it.season.is_empty() {
        tip.push_str(&format!(" · {}", it.season));
    }
    resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand);
    out
}

// ---------------------------------------------------------------------------
// Window chrome
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
pub enum WinBtn {
    Min,
    Max,
    Close,
}

pub fn win_button(ui: &mut Ui, kind: WinBtn) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(46.0, 35.0), Sense::click());
    let h = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.1);
    let p = ui.painter();
    if h > 0.01 {
        let bg = match kind {
            WinBtn::Close => DANGER,
            _ => BTN_HOVER,
        };
        p.rect_filled(rect, Rounding::ZERO, tint(bg, (h * 255.0) as u8));
    }
    let col = lerp_c(TEXT2, Color32::WHITE, h);
    let (glyph, size) = match kind {
        WinBtn::Min => (I_MIN, 15.0),
        WinBtn::Max => (I_MAX, 12.5),
        WinBtn::Close => (I_CLOSE, 15.0),
    };
    p.text(rect.center(), egui::Align2::CENTER_CENTER, glyph, regular(size), col);
    resp.clicked()
}

/// Borderless-window title bar: drag to move, double-click to maximize.
/// `left` draws the title content. Returns true when Close was clicked.
pub fn title_bar(ctx: &egui::Context, id: &str, left: impl FnOnce(&mut Ui)) -> bool {
    let mut close = false;
    egui::TopBottomPanel::top(egui::Id::new(("title", id)))
        .exact_height(35.0)
        .show_separator_line(false)
        .frame(egui::Frame::none().fill(WIN).inner_margin(Margin { left: 14.0, ..Default::default() }))
        .show(ctx, |ui| {
            let bar = ui.interact(ui.max_rect(), egui::Id::new(("title_drag", id)), Sense::click_and_drag());
            if bar.drag_started_by(egui::PointerButton::Primary) {
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            if bar.double_clicked_by(egui::PointerButton::Primary) {
                let m = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!m));
            }
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                left(ui);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    if win_button(ui, WinBtn::Close) {
                        close = true;
                    }
                    if win_button(ui, WinBtn::Max) {
                        let m = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!m));
                    }
                    if win_button(ui, WinBtn::Min) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                    }
                });
            });
        });
    close
}

/// The small rounded-square app logo in the accent colour.
pub fn logo(ui: &mut Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let mut m = egui::Mesh::default();
    let (a, b) = (accent_light(), shade(accent(), 0.62));
    m.colored_vertex(rect.left_top(), a);
    m.colored_vertex(rect.right_top(), lerp_c(a, b, 0.5));
    m.colored_vertex(rect.right_bottom(), b);
    m.colored_vertex(rect.left_bottom(), lerp_c(a, b, 0.5));
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    // Clip the square's corners by drawing it, then rounding with a stroke of
    // the background colour.
    ui.painter().add(egui::Shape::mesh(m));
    ui.painter().rect_stroke(rect.expand(1.0), Rounding::same(6.0), Stroke::new(2.5_f32, WIN));
}

pub fn resize_grip(ctx: &egui::Context, salt: &str) {
    let r = ctx.screen_rect();
    let grip = Rect::from_min_max(pos2(r.right() - 16.0, r.bottom() - 16.0), r.max);
    egui::Area::new(egui::Id::new(("resize_grip", salt)))
        .order(egui::Order::Foreground)
        .fixed_pos(grip.min)
        .show(ctx, |ui| {
            let resp = ui.interact(grip, egui::Id::new(("resize_grip_i", salt)), Sense::drag());
            if resp.hovered() || resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeNwSe);
            }
            let p = ui.painter();
            for i in 0..3 {
                let o = 4.0 + i as f32 * 4.0;
                p.line_segment(
                    [pos2(grip.right() - o, grip.bottom() - 3.0), pos2(grip.right() - 3.0, grip.bottom() - o)],
                    Stroke::new(1.0_f32, Color32::from_rgb(62, 63, 68)),
                );
            }
            if resp.drag_started() {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::BeginResize(egui::ResizeDirection::SouthEast));
            }
        });
}

/// Horizontal gradient (left colour → right colour) over `rect`.
pub fn hgradient(p: &egui::Painter, rect: Rect, left: Color32, right: Color32) {
    let mut m = egui::Mesh::default();
    m.colored_vertex(rect.left_top(), left);
    m.colored_vertex(rect.right_top(), right);
    m.colored_vertex(rect.right_bottom(), right);
    m.colored_vertex(rect.left_bottom(), left);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(m));
}

pub fn center_text(p: &egui::Painter, at: Pos2, text: &str, font: FontId, col: Color32) {
    p.text(at, egui::Align2::CENTER_CENTER, text, font, col);
}
