// FN Locker Display — a virtualized Fortnite-locker gallery (egui).
// Reads cosmetics.json (from arg 1, or ./cosmetics.json) and shows it in three views:
//   Overview — counts per type + recently added
//   Grid     — sidebar filters, virtualized card grid, detail panel
//   List     — compact sortable table
// Only on-screen rows request their images, so 2000+ items stay smooth.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{
    self, pos2, vec2, Align, Color32, FontId, Layout, Margin, Rect, RichText, Rounding, Sense,
    Stroke, Vec2,
};
use egui_extras::{Column, TableBuilder};
use serde::Deserialize;

// ---------------------------------------------------------------------------
// Data
// ---------------------------------------------------------------------------

#[derive(Deserialize, Clone, Default)]
struct Images {
    icon: Option<String>,
    #[serde(rename = "smallIcon")]
    small_icon: Option<String>,
    #[serde(default)]
    featured: Option<String>,
}

#[derive(Deserialize, Clone)]
struct Item {
    #[serde(default)]
    template_id: String,
    #[serde(rename = "type")]
    typ: String,
    name: String,
    #[serde(default)]
    rarity: String,
    #[serde(default)]
    added: Option<String>,
    #[serde(default)]
    season: String,
    #[serde(default)]
    season_num: Option<i64>,
    #[serde(default)]
    images: Images,
}

impl Item {
    fn small_url(&self) -> Option<&str> {
        self.images
            .small_icon
            .as_deref()
            .or(self.images.icon.as_deref())
    }
    fn big_url(&self) -> Option<&str> {
        self.images
            .icon
            .as_deref()
            .or(self.images.featured.as_deref())
            .or(self.images.small_icon.as_deref())
    }
    fn added_date(&self) -> &str {
        self.added
            .as_deref()
            .map(|s| &s[..s.len().min(10)])
            .unwrap_or("")
    }
}

#[derive(Deserialize)]
struct Locker {
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    total: usize,
    #[serde(default)]
    items: Vec<Item>,
}

// Display order: (json key, plural label, singular label).
const TYPE_ORDER: &[(&str, &str, &str)] = &[
    ("outfit", "Outfits", "Outfit"),
    ("backpack", "Back Blings", "Back Bling"),
    ("pickaxe", "Pickaxes", "Pickaxe"),
    ("glider", "Gliders", "Glider"),
    ("emote", "Emotes", "Emote"),
    ("contrail", "Contrails", "Contrail"),
    ("wrap", "Wraps", "Wrap"),
    ("loadingscreen", "Loading Screens", "Loading Screen"),
    ("music", "Music", "Music"),
    ("spray", "Sprays", "Spray"),
    ("emoji", "Emoticons", "Emoticon"),
    ("toy", "Toys", "Toy"),
    ("petcarrier", "Pets", "Pet"),
    ("pet", "Pets", "Pet"),
    ("unknown", "Other", "Other"),
];

fn type_singular(key: &str) -> &str {
    TYPE_ORDER
        .iter()
        .find(|(k, _, _)| *k == key)
        .map(|(_, _, s)| *s)
        .unwrap_or(key)
}

fn rarity_color(r: &str) -> Color32 {
    match r.to_ascii_lowercase().as_str() {
        "common" => Color32::from_rgb(150, 155, 160),
        "uncommon" => Color32::from_rgb(95, 174, 47),
        "rare" => Color32::from_rgb(58, 142, 230),
        "epic" => Color32::from_rgb(162, 79, 214),
        "legendary" => Color32::from_rgb(232, 134, 44),
        "mythic" => Color32::from_rgb(242, 214, 63),
        "icon" | "ic_series" | "iconseries" => Color32::from_rgb(61, 215, 201),
        "marvel" => Color32::from_rgb(237, 43, 43),
        "dc" => Color32::from_rgb(80, 120, 210),
        "gaming" | "gaminglegends" => Color32::from_rgb(90, 100, 210),
        "starwars" => Color32::from_rgb(222, 196, 60),
        "shadow" | "dark" => Color32::from_rgb(190, 70, 200),
        "slurp" | "frozen" | "lava" => Color32::from_rgb(70, 190, 210),
        _ => Color32::from_rgb(120, 125, 132),
    }
}

fn rarity_label(r: &str) -> String {
    match r.to_ascii_lowercase().as_str() {
        "icon" | "ic_series" | "iconseries" => "Icon Series".into(),
        "dc" => "DC".into(),
        "gaming" | "gaminglegends" => "Gaming Legends".into(),
        "starwars" => "Star Wars".into(),
        _ => cap_first(r),
    }
}

// Lower rank = shown first when sorting by rarity.
fn rarity_rank(r: &str) -> u8 {
    match r.to_ascii_lowercase().as_str() {
        "mythic" | "icon" | "iconseries" | "ic_series" => 0,
        "legendary" | "marvel" | "dc" | "starwars" | "gaming" | "gaminglegends"
        | "transcendent" => 1,
        "epic" | "shadow" | "dark" | "slurp" | "lava" | "frozen" => 2,
        "rare" => 3,
        "uncommon" => 4,
        "common" => 5,
        _ => 6,
    }
}

fn cap_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn short(name: &str, max: usize) -> String {
    if name.chars().count() <= max {
        name.to_string()
    } else {
        let mut s: String = name.chars().take(max.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

fn tint(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

/// Replace egui's default proportional font with a cleaner system UI font,
/// if one can be found. Falls back silently to the built-in font.
fn install_fonts(ctx: &egui::Context) {
    const CANDIDATES: &[&str] = &[
        "C:/Windows/Fonts/segoeui.ttf",              // Windows
        "/System/Library/Fonts/SFNS.ttf",            // macOS
        "/Library/Fonts/Arial.ttf",                  // macOS fallback
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", // Linux
        "/usr/share/fonts/TTF/DejaVuSans.ttf",       // Linux (Arch)
    ];
    for path in CANDIDATES {
        if let Ok(bytes) = std::fs::read(path) {
            let mut fonts = egui::FontDefinitions::default();
            fonts
                .font_data
                .insert("ui".to_owned(), egui::FontData::from_owned(bytes));
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "ui".to_owned());
            ctx.set_fonts(fonts);
            return;
        }
    }
}

// ---------------------------------------------------------------------------
// Custom (borderless) window chrome
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum WinBtn {
    Min,
    Max,
    Close,
}

/// A minimize / maximize / close button drawn to match the app.
fn window_button(ui: &mut egui::Ui, ctx: &egui::Context, kind: WinBtn) {
    let (rect, resp) = ui.allocate_exact_size(vec2(34.0, 26.0), Sense::click());
    let hov = resp.hovered();
    {
        let p = ui.painter();
        if hov {
            let bg = match kind {
                WinBtn::Close => Color32::from_rgb(196, 43, 43),
                _ => Color32::from_rgb(52, 52, 60),
            };
            p.rect_filled(rect, Rounding::same(5.0), bg);
        }
        let col = if hov {
            Color32::WHITE
        } else {
            Color32::from_rgb(188, 188, 194)
        };
        let s = Stroke::new(1.3_f32, col);
        let c = rect.center();
        match kind {
            WinBtn::Min => {
                p.line_segment([pos2(c.x - 5.0, c.y + 3.0), pos2(c.x + 5.0, c.y + 3.0)], s);
            }
            WinBtn::Max => {
                p.rect_stroke(Rect::from_center_size(c, Vec2::splat(9.0)), Rounding::same(1.0), s);
            }
            WinBtn::Close => {
                p.line_segment([pos2(c.x - 5.0, c.y - 5.0), pos2(c.x + 5.0, c.y + 5.0)], s);
                p.line_segment([pos2(c.x - 5.0, c.y + 5.0), pos2(c.x + 5.0, c.y - 5.0)], s);
            }
        }
    }
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        match kind {
            WinBtn::Min => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
            WinBtn::Max => {
                let m = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!m));
            }
            WinBtn::Close => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
    }
}

/// A small drag-to-resize grip in the bottom-right corner (borderless windows
/// have no native resize border).
fn resize_grip(ctx: &egui::Context) {
    let r = ctx.screen_rect();
    let size = 16.0;
    let grip = Rect::from_min_max(pos2(r.right() - size, r.bottom() - size), r.max);
    egui::Area::new(egui::Id::new("resize_grip"))
        .order(egui::Order::Foreground)
        .fixed_pos(grip.min)
        .show(ctx, |ui| {
            let resp = ui.interact(grip, egui::Id::new("resize_grip_i"), Sense::drag());
            if resp.hovered() || resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeNwSe);
            }
            let p = ui.painter();
            let col = Color32::from_rgb(92, 92, 100);
            for i in 0..3 {
                let o = 4.0 + i as f32 * 4.0;
                p.line_segment(
                    [
                        pos2(grip.right() - o, grip.bottom() - 3.0),
                        pos2(grip.right() - 3.0, grip.bottom() - o),
                    ],
                    Stroke::new(1.0_f32, col),
                );
            }
            if resp.drag_started() {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::BeginResize(
                        egui::ResizeDirection::SouthEast,
                    ));
            }
        });
}

// ---------------------------------------------------------------------------
// Theme
// ---------------------------------------------------------------------------

const BG: Color32 = Color32::from_rgb(20, 20, 22);
const BAR_BG: Color32 = Color32::from_rgb(24, 24, 27);
const SIDE_BG: Color32 = Color32::from_rgb(23, 23, 26);
const CARD_BG: Color32 = Color32::from_rgb(33, 33, 39);
const IMG_BG: Color32 = Color32::from_rgb(40, 40, 47);
const BORDER: Color32 = Color32::from_rgb(38, 38, 44);
const ROW_SEL: Color32 = Color32::from_rgb(42, 58, 82);
const ACCENT: Color32 = Color32::from_rgb(77, 163, 255);
const ON_ACCENT: Color32 = Color32::from_rgb(13, 20, 32);
const TEXT: Color32 = Color32::from_rgb(230, 230, 232);
const MUTED: Color32 = Color32::from_rgb(154, 154, 163);

// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------

#[derive(PartialEq, Clone, Copy)]
enum View {
    Overview,
    Grid,
    List,
}

#[derive(PartialEq, Clone, Copy)]
enum Sort {
    Type,
    Name,
    Rarity,
    Newest,
    Oldest,
}

impl Sort {
    fn label(self) -> &'static str {
        match self {
            Sort::Type => "Type",
            Sort::Name => "Name",
            Sort::Rarity => "Rarity",
            Sort::Newest => "Newest",
            Sort::Oldest => "Oldest",
        }
    }
}

/// Everything computed once from the locker.
struct Index {
    types: Vec<(&'static str, &'static str, usize)>, // key, plural label, count
    rarities: Vec<String>,
    seasons: Vec<String>, // ordered by season_num
    newest: Vec<usize>,   // item indices, newest first
    total: usize,
}

impl Index {
    fn build(l: &Locker) -> Self {
        let types = TYPE_ORDER
            .iter()
            .map(|(k, label, _)| (*k, *label, l.items.iter().filter(|i| i.typ == *k).count()))
            .filter(|(_, _, n)| *n > 0)
            .collect();

        let mut rarities: Vec<String> = l
            .items
            .iter()
            .map(|i| i.rarity.clone())
            .filter(|r| !r.is_empty())
            .collect();
        rarities.sort_by(|a, b| rarity_rank(a).cmp(&rarity_rank(b)).then(a.cmp(b)));
        rarities.dedup();

        let mut m = std::collections::BTreeMap::new();
        for it in &l.items {
            if !it.season.is_empty() {
                m.insert(it.season_num.unwrap_or(i64::MAX), it.season.clone());
            }
        }

        let mut newest: Vec<usize> = (0..l.items.len()).collect();
        newest.sort_by(|&a, &b| l.items[b].added.cmp(&l.items[a].added));

        Self {
            types,
            rarities,
            seasons: m.into_values().collect(),
            newest,
            total: l.total.max(l.items.len()),
        }
    }
}

#[derive(Default)]
struct Filters {
    search: String,
    typ: Option<String>,
    rarity: Option<String>,
    season: Option<String>,
}

impl Filters {
    fn any(&self) -> bool {
        !self.search.is_empty()
            || self.typ.is_some()
            || self.rarity.is_some()
            || self.season.is_some()
    }
}

struct State {
    view: View,
    sort: Sort,
    f: Filters,
    selected: Option<usize>, // index into locker.items
}

struct App {
    data: Option<(Locker, Index)>,
    error: Option<String>,
    st: State,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        install_fonts(&cc.egui_ctx);

        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG;
        visuals.window_fill = BG;
        visuals.extreme_bg_color = CARD_BG; // text edit background
        visuals.selection.bg_fill = Color32::from_rgb(47, 74, 112);
        visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
        visuals.widgets.inactive.rounding = Rounding::same(6.0);
        visuals.widgets.hovered.rounding = Rounding::same(6.0);
        visuals.widgets.active.rounding = Rounding::same(6.0);
        cc.egui_ctx.set_visuals(visuals);

        let path = std::env::args()
            .nth(1)
            .unwrap_or_else(|| "cosmetics.json".to_string());
        let (data, error) = match std::fs::read_to_string(&path) {
            Ok(s) => match serde_json::from_str::<Locker>(&s) {
                Ok(l) => {
                    let ix = Index::build(&l);
                    (Some((l, ix)), None)
                }
                Err(e) => (None, Some(format!("Could not parse {path}: {e}"))),
            },
            Err(e) => (
                None,
                Some(format!("Could not open {path}: {e}\nRun this app in the folder that holds cosmetics.json, or pass its path as an argument.")),
            ),
        };
        Self {
            data,
            error,
            st: State {
                view: View::Overview,
                sort: Sort::Type,
                f: Filters::default(),
                selected: None,
            },
        }
    }
}

// ---------------------------------------------------------------------------
// Small widgets
// ---------------------------------------------------------------------------

/// A full-width sidebar row: label on the left, optional count on the right,
/// optional colour swatch in front.
fn nav_row(
    ui: &mut egui::Ui,
    selected: bool,
    label: &str,
    right: &str,
    dot: Option<Color32>,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if selected {
            p.rect_filled(rect, Rounding::same(6.0), ROW_SEL);
        } else if resp.hovered() {
            p.rect_filled(rect, Rounding::same(6.0), Color32::from_rgb(32, 32, 37));
        }
        let mut x = rect.min.x + 10.0;
        if let Some(c) = dot {
            let sw = Rect::from_center_size(pos2(x + 5.0, rect.center().y), Vec2::splat(10.0));
            p.rect_filled(sw, Rounding::same(3.0), c);
            x += 20.0;
        }
        let fg = if selected { Color32::WHITE } else { TEXT };
        p.text(
            pos2(x, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            FontId::proportional(13.0),
            fg,
        );
        if !right.is_empty() {
            p.text(
                pos2(rect.max.x - 10.0, rect.center().y),
                egui::Align2::RIGHT_CENTER,
                right,
                FontId::monospace(12.0),
                MUTED,
            );
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn section_label(ui: &mut egui::Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(text).size(11.0).strong().color(MUTED));
    ui.add_space(2.0);
}

fn pill(ui: &mut egui::Ui, text: &str, fill: Color32, fg: Color32) {
    egui::Frame::none()
        .fill(fill)
        .rounding(Rounding::same(10.0))
        .inner_margin(Margin::symmetric(8.0, 2.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).strong().color(fg));
        });
}

fn accent_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).strong().color(ON_ACCENT))
            .fill(ACCENT)
            .min_size(vec2(0.0, 32.0)),
    )
}

fn plain_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).color(TEXT))
            .fill(CARD_BG)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .min_size(vec2(0.0, 32.0)),
    )
}

/// Rarity-tinted square with the item's image fading in on top.
fn thumb(ui: &mut egui::Ui, rect: Rect, it: &Item, url: Option<&str>, round: f32) {
    let p = ui.painter_at(rect);
    p.rect_filled(rect, Rounding::same(round), IMG_BG);
    p.rect_filled(
        rect,
        Rounding::same(round),
        tint(rarity_color(&it.rarity), 16),
    );
    if let Some(u) = url {
        ui.put(
            rect,
            egui::Image::new(u)
                .maintain_aspect_ratio(true)
                .fit_to_exact_size(rect.size())
                .rounding(Rounding::same(round))
                .show_loading_spinner(false),
        );
    }
}

/// One grid card. Returns true when clicked.
fn draw_card(ui: &mut egui::Ui, it: &Item, w: f32, h: f32, selected: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    if !ui.is_rect_visible(rect) {
        return false;
    }
    let p = ui.painter_at(rect.expand(2.0));
    p.rect_filled(rect, Rounding::same(8.0), CARD_BG);

    let pad = 5.0;
    let img = Rect::from_min_size(rect.min + vec2(pad, pad), Vec2::splat(w - pad * 2.0));
    thumb(ui, img, it, it.small_url(), 5.0);

    let bar = Rect::from_min_max(
        pos2(rect.min.x, img.max.y + 3.0),
        pos2(rect.max.x, img.max.y + 6.0),
    );
    p.rect_filled(bar, Rounding::ZERO, rarity_color(&it.rarity));

    p.text(
        pos2(rect.min.x + 8.0, bar.max.y + 5.0),
        egui::Align2::LEFT_TOP,
        short(&it.name, 17),
        FontId::proportional(12.5),
        TEXT,
    );
    p.text(
        pos2(rect.min.x + 8.0, bar.max.y + 22.0),
        egui::Align2::LEFT_TOP,
        type_singular(&it.typ),
        FontId::proportional(11.0),
        MUTED,
    );

    if selected {
        p.rect_stroke(rect, Rounding::same(8.0), Stroke::new(2.0_f32, ACCENT));
    } else if resp.hovered() {
        p.rect_stroke(
            rect,
            Rounding::same(8.0),
            Stroke::new(1.0_f32, Color32::from_rgb(70, 70, 80)),
        );
    }

    let mut tip = format!("{}  ·  {}", it.name, rarity_label(&it.rarity));
    if !it.season.is_empty() {
        tip.push_str(&format!("\n{}", it.season));
    }
    if !it.added_date().is_empty() {
        tip.push_str(&format!("  ·  added {}", it.added_date()));
    }
    resp.on_hover_text(tip).clicked()
}

// ---------------------------------------------------------------------------
// Filtering / sorting
// ---------------------------------------------------------------------------

fn filtered(l: &Locker, f: &Filters, sort: Sort) -> Vec<usize> {
    let q = f.search.to_lowercase();
    let mut v: Vec<usize> = l
        .items
        .iter()
        .enumerate()
        .filter(|(_, it)| {
            f.typ.as_deref().map_or(true, |t| it.typ == t)
                && f.rarity.as_deref().map_or(true, |r| it.rarity == r)
                && f.season.as_deref().map_or(true, |s| it.season == s)
                && (q.is_empty()
                    || it.name.to_lowercase().contains(&q)
                    || it.template_id.to_lowercase().contains(&q))
        })
        .map(|(i, _)| i)
        .collect();
    let items = &l.items;
    match sort {
        Sort::Type => {} // file order is already type, then name
        Sort::Name => v.sort_by_cached_key(|&i| items[i].name.to_lowercase()),
        Sort::Rarity => v.sort_by(|&a, &b| {
            rarity_rank(&items[a].rarity)
                .cmp(&rarity_rank(&items[b].rarity))
                .then(
                    items[a]
                        .name
                        .to_lowercase()
                        .cmp(&items[b].name.to_lowercase()),
                )
        }),
        Sort::Newest => v.sort_by(|&a, &b| items[b].added.cmp(&items[a].added)),
        Sort::Oldest => v.sort_by(|&a, &b| items[a].added.cmp(&items[b].added)),
    }
    v
}

// ---------------------------------------------------------------------------
// Panels
// ---------------------------------------------------------------------------

impl State {
    fn top_bar(&mut self, ctx: &egui::Context, l: &Locker, ix: &Index) {
        egui::TopBottomPanel::top("top")
            .frame(
                egui::Frame::none()
                    .fill(BAR_BG)
                    .inner_margin(Margin::symmetric(16.0, 10.0)),
            )
            .show(ctx, |ui| {
                // Custom title bar: drag empty areas to move, double-click to (un)maximize.
                let bar = ui.interact(
                    ui.max_rect(),
                    egui::Id::new("title_bar_drag"),
                    Sense::click_and_drag(),
                );
                if bar.drag_started_by(egui::PointerButton::Primary) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                if bar.double_clicked_by(egui::PointerButton::Primary) {
                    let m = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!m));
                }

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{}'s Locker", l.display_name))
                            .size(20.0)
                            .strong()
                            .color(TEXT),
                    );
                    ui.label(
                        RichText::new(format!("{} cosmetics", thousands(ix.total))).color(MUTED),
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        window_button(ui, ctx, WinBtn::Close);
                        window_button(ui, ctx, WinBtn::Max);
                        window_button(ui, ctx, WinBtn::Min);
                        ui.add_space(12.0);
                        let r = ui.add(
                            egui::TextEdit::singleline(&mut self.f.search)
                                .hint_text("Search name or ID…")
                                .desired_width(230.0)
                                .margin(Margin::symmetric(8.0, 6.0)),
                        );
                        if r.changed() && self.view == View::Overview {
                            self.view = View::Grid;
                        }
                        ui.add_space(8.0);
                        ui.selectable_value(&mut self.view, View::List, "List");
                        ui.selectable_value(&mut self.view, View::Grid, "Grid");
                        ui.selectable_value(&mut self.view, View::Overview, "Overview");
                    });
                });

                if self.view != View::Overview {
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Sort").color(MUTED));
                        for s in [
                            Sort::Type,
                            Sort::Name,
                            Sort::Rarity,
                            Sort::Newest,
                            Sort::Oldest,
                        ] {
                            ui.selectable_value(&mut self.sort, s, s.label());
                        }
                        ui.separator();
                        ui.label(RichText::new("Season").color(MUTED));
                        egui::ComboBox::from_id_salt("season")
                            .selected_text(self.f.season.as_deref().unwrap_or("All seasons"))
                            .width(180.0)
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_label(self.f.season.is_none(), "All seasons")
                                    .clicked()
                                {
                                    self.f.season = None;
                                }
                                for s in &ix.seasons {
                                    let sel = self.f.season.as_deref() == Some(s.as_str());
                                    if ui.selectable_label(sel, s).clicked() {
                                        self.f.season = if sel { None } else { Some(s.clone()) };
                                    }
                                }
                            });
                        if self.f.any() {
                            ui.separator();
                            if ui.link("Clear filters").clicked() {
                                self.f = Filters::default();
                            }
                        }
                    });
                }
            });
    }

    fn sidebar(&mut self, ctx: &egui::Context, ix: &Index) {
        egui::SidePanel::left("filters")
            .resizable(false)
            .exact_width(220.0)
            .frame(
                egui::Frame::none()
                    .fill(SIDE_BG)
                    .inner_margin(Margin::symmetric(10.0, 12.0))
                    .stroke(Stroke::new(1.0_f32, BORDER)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false; 2])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        section_label(ui, "TYPE");
                        if nav_row(ui, self.f.typ.is_none(), "All", &thousands(ix.total), None)
                            .clicked()
                        {
                            self.f.typ = None;
                        }
                        for (key, label, n) in &ix.types {
                            let sel = self.f.typ.as_deref() == Some(*key);
                            if nav_row(ui, sel, label, &thousands(*n), None).clicked() {
                                self.f.typ = if sel { None } else { Some((*key).to_string()) };
                            }
                        }
                        ui.add_space(14.0);
                        section_label(ui, "RARITY");
                        if nav_row(
                            ui,
                            self.f.rarity.is_none(),
                            "All rarities",
                            "",
                            Some(Color32::from_gray(90)),
                        )
                        .clicked()
                        {
                            self.f.rarity = None;
                        }
                        for r in &ix.rarities {
                            let sel = self.f.rarity.as_deref() == Some(r.as_str());
                            if nav_row(ui, sel, &rarity_label(r), "", Some(rarity_color(r)))
                                .clicked()
                            {
                                self.f.rarity = if sel { None } else { Some(r.clone()) };
                            }
                        }
                    });
            });
    }

    fn detail_panel(&mut self, ctx: &egui::Context, l: &Locker) {
        let Some(i) = self.selected else { return };
        let Some(it) = l.items.get(i) else { return };
        egui::SidePanel::right("detail")
            .resizable(false)
            .exact_width(280.0)
            .frame(
                egui::Frame::none()
                    .fill(SIDE_BG)
                    .inner_margin(Margin::same(16.0))
                    .stroke(Stroke::new(1.0_f32, BORDER)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("DETAILS").size(11.0).strong().color(MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("×").on_hover_text("Close (Esc)").clicked() {
                            self.selected = None;
                        }
                    });
                });
                ui.add_space(8.0);

                let w = ui.available_width();
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(w), Sense::hover());
                thumb(ui, rect, it, it.big_url(), 10.0);
                let bar = Rect::from_min_max(pos2(rect.min.x, rect.max.y - 4.0), rect.max);
                ui.painter().rect_filled(
                    bar,
                    Rounding {
                        nw: 0.0,
                        ne: 0.0,
                        sw: 10.0,
                        se: 10.0,
                    },
                    rarity_color(&it.rarity),
                );

                ui.add_space(12.0);
                ui.label(RichText::new(&it.name).size(20.0).strong().color(TEXT));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    pill(ui, &rarity_label(&it.rarity), rarity_color(&it.rarity), BG);
                    pill(
                        ui,
                        type_singular(&it.typ),
                        Color32::from_rgb(42, 42, 49),
                        TEXT,
                    );
                });
                ui.add_space(12.0);

                egui::Grid::new("meta")
                    .num_columns(2)
                    .spacing([12.0, 8.0])
                    .show(ui, |ui| {
                        let row = |ui: &mut egui::Ui, k: &str, v: &str| {
                            ui.label(RichText::new(k).color(MUTED));
                            ui.label(RichText::new(if v.is_empty() { "—" } else { v }).color(TEXT));
                            ui.end_row();
                        };
                        row(ui, "Season", &it.season);
                        row(ui, "Added", it.added_date());
                        ui.label(RichText::new("ID").color(MUTED));
                        ui.add(
                            egui::Label::new(
                                RichText::new(&it.template_id)
                                    .monospace()
                                    .size(11.5)
                                    .color(TEXT),
                            )
                            .wrap(),
                        );
                        ui.end_row();
                    });

                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.horizontal(|ui| {
                        let half = (ui.available_width() - 8.0) / 2.0;
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if ui
                            .add_sized(
                                [half, 34.0],
                                egui::Button::new(
                                    RichText::new("Copy ID").strong().color(ON_ACCENT),
                                )
                                .fill(ACCENT),
                            )
                            .clicked()
                        {
                            ui.ctx().copy_text(it.template_id.clone());
                        }
                        let img = it.big_url();
                        let open = ui.add_enabled(
                            img.is_some(),
                            egui::Button::new(RichText::new("Open image").color(TEXT))
                                .fill(CARD_BG)
                                .stroke(Stroke::new(1.0_f32, BORDER))
                                .min_size(vec2(half, 34.0)),
                        );
                        if open.clicked() {
                            if let Some(u) = img {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(u));
                            }
                        }
                    });
                });
            });
    }

    fn status_bar(&self, ctx: &egui::Context, shown: usize, ix: &Index) {
        egui::TopBottomPanel::bottom("status")
            .frame(
                egui::Frame::none()
                    .fill(BAR_BG)
                    .inner_margin(Margin::symmetric(16.0, 5.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "Showing {} of {}",
                            thousands(shown),
                            thousands(ix.total)
                        ))
                        .size(12.0)
                        .color(MUTED),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("Sorted by {}", self.sort.label()))
                                .size(12.0)
                                .color(MUTED),
                        );
                    });
                });
            });
    }

    fn empty_state(&mut self, ui: &mut egui::Ui) {
        ui.add_space(60.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new("No cosmetics match your filters")
                    .size(16.0)
                    .color(TEXT),
            );
            ui.add_space(10.0);
            if plain_button(ui, "  Clear filters  ").clicked() {
                self.f = Filters::default();
            }
        });
    }

    // --- View A: grid -----------------------------------------------------

    fn grid_view(&mut self, ui: &mut egui::Ui, l: &Locker, list: &[usize]) {
        if list.is_empty() {
            return self.empty_state(ui);
        }
        let gap = 12.0;
        let avail = ui.available_width();
        let min_w = 124.0;
        let cols = (((avail + gap) / (min_w + gap)).floor() as usize).max(1);
        let col_w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).floor();
        let row_h = col_w + 44.0;

        ui.spacing_mut().item_spacing = vec2(gap, gap);
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show_rows(ui, row_h, list.len().div_ceil(cols), |ui, range| {
                for r in range {
                    ui.horizontal(|ui| {
                        for &i in list.iter().skip(r * cols).take(cols) {
                            if draw_card(ui, &l.items[i], col_w, row_h, self.selected == Some(i)) {
                                self.selected = if self.selected == Some(i) {
                                    None
                                } else {
                                    Some(i)
                                };
                            }
                        }
                    });
                }
            });
    }

    // --- View B: list -----------------------------------------------------

    fn header_cell(&mut self, ui: &mut egui::Ui, label: &str, sort: Sort) {
        let active =
            self.sort == sort || (matches!(sort, Sort::Newest) && self.sort == Sort::Oldest);
        let txt = RichText::new(label).size(11.5).strong().color(if active {
            Color32::WHITE
        } else {
            MUTED
        });
        let resp = ui
            .add(egui::Label::new(txt).sense(Sense::click()))
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if active {
            // small painted triangle: up = ascending/oldest, down = default
            let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
            let c = r.center();
            let pts = if self.sort == Sort::Oldest {
                vec![
                    pos2(c.x - 4.0, c.y + 2.5),
                    pos2(c.x + 4.0, c.y + 2.5),
                    pos2(c.x, c.y - 2.5),
                ]
            } else {
                vec![
                    pos2(c.x - 4.0, c.y - 2.5),
                    pos2(c.x + 4.0, c.y - 2.5),
                    pos2(c.x, c.y + 2.5),
                ]
            };
            ui.painter().add(egui::Shape::convex_polygon(
                pts,
                Color32::WHITE,
                Stroke::NONE,
            ));
        }
        if resp.clicked() {
            self.sort = match (sort, self.sort) {
                (Sort::Newest, Sort::Newest) => Sort::Oldest,
                (Sort::Newest, _) => Sort::Newest,
                (s, _) => s,
            };
        }
    }

    fn list_view(&mut self, ui: &mut egui::Ui, l: &Locker, list: &[usize]) {
        if list.is_empty() {
            return self.empty_state(ui);
        }
        let mut clicked: Option<usize> = None;
        TableBuilder::new(ui)
            .striped(false)
            .resizable(false)
            .auto_shrink([false; 2])
            .sense(Sense::click())
            .cell_layout(Layout::left_to_right(Align::Center))
            .column(Column::exact(48.0))
            .column(Column::remainder().at_least(160.0))
            .column(Column::exact(120.0))
            .column(Column::exact(130.0))
            .column(Column::exact(170.0))
            .column(Column::exact(96.0))
            .header(30.0, |mut h| {
                h.col(|_| {});
                h.col(|ui| self.header_cell(ui, "NAME", Sort::Name));
                h.col(|ui| self.header_cell(ui, "TYPE", Sort::Type));
                h.col(|ui| self.header_cell(ui, "RARITY", Sort::Rarity));
                h.col(|ui| self.header_cell(ui, "SEASON", Sort::Newest));
                h.col(|ui| self.header_cell(ui, "ADDED", Sort::Newest));
            })
            .body(|body| {
                body.rows(46.0, list.len(), |mut row| {
                    let i = list[row.index()];
                    let it = &l.items[i];
                    row.set_selected(self.selected == Some(i));
                    let mut hit = false;
                    let (_, r) = row.col(|ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                        thumb(ui, rect, it, it.small_url(), 6.0);
                        let bar = Rect::from_min_max(pos2(rect.min.x, rect.max.y - 3.0), rect.max);
                        ui.painter().rect_filled(
                            bar,
                            Rounding {
                                nw: 0.0,
                                ne: 0.0,
                                sw: 6.0,
                                se: 6.0,
                            },
                            rarity_color(&it.rarity),
                        );
                    });
                    hit |= r.clicked();
                    let (_, r) = row.col(|ui| {
                        ui.add(
                            egui::Label::new(RichText::new(&it.name).strong().color(TEXT))
                                .selectable(false)
                                .truncate(),
                        );
                    });
                    hit |= r.clicked();
                    let (_, r) = row.col(|ui| {
                        ui.add(
                            egui::Label::new(RichText::new(type_singular(&it.typ)).color(MUTED))
                                .selectable(false),
                        );
                    });
                    hit |= r.clicked();
                    let (_, r) = row.col(|ui| {
                        let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                        ui.painter()
                            .circle_filled(dot.center(), 4.0, rarity_color(&it.rarity));
                        ui.add(
                            egui::Label::new(RichText::new(rarity_label(&it.rarity)).color(TEXT))
                                .selectable(false),
                        );
                    });
                    hit |= r.clicked();
                    let (_, r) = row.col(|ui| {
                        ui.add(
                            egui::Label::new(RichText::new(&it.season).color(MUTED))
                                .selectable(false)
                                .truncate(),
                        );
                    });
                    hit |= r.clicked();
                    let (_, r) = row.col(|ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(it.added_date())
                                    .monospace()
                                    .size(12.0)
                                    .color(MUTED),
                            )
                            .selectable(false),
                        );
                    });
                    hit |= r.clicked();
                    if hit {
                        clicked = Some(i);
                    }
                });
            });
        if let Some(i) = clicked {
            self.selected = if self.selected == Some(i) {
                None
            } else {
                Some(i)
            };
        }
    }

    // --- View C: overview -------------------------------------------------

    fn overview(&mut self, ui: &mut egui::Ui, l: &Locker, ix: &Index) {
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("LOCKER").size(11.0).strong().color(MUTED));
                        ui.label(
                            RichText::new(format!("{}'s Locker", l.display_name))
                                .size(32.0)
                                .strong()
                                .color(TEXT),
                        );
                        ui.label(
                            RichText::new(format!(
                                "{} cosmetics across {} types",
                                thousands(ix.total),
                                ix.types.len()
                            ))
                            .size(14.0)
                            .color(MUTED),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if accent_button(ui, "  Browse all  ").clicked() {
                            self.f = Filters::default();
                            self.view = View::Grid;
                        }
                    });
                });
                ui.add_space(20.0);
                ui.separator();
                ui.add_space(14.0);

                // --- tiles per type
                ui.label(RichText::new("By type").size(16.0).strong().color(TEXT));
                ui.add_space(8.0);
                let gap = 12.0;
                let avail = ui.available_width();
                let cols = (((avail + gap) / (180.0 + gap)).floor() as usize).max(1);
                let tile_w = (avail - gap * (cols as f32 - 1.0)) / cols as f32;
                let max_n = ix.types.iter().map(|t| t.2).max().unwrap_or(1).max(1);
                ui.spacing_mut().item_spacing = vec2(gap, gap);
                for chunk in ix.types.chunks(cols) {
                    ui.horizontal(|ui| {
                        for (key, label, n) in chunk {
                            let (rect, resp) =
                                ui.allocate_exact_size(vec2(tile_w, 92.0), Sense::click());
                            let p = ui.painter_at(rect);
                            p.rect_filled(
                                rect,
                                Rounding::same(10.0),
                                if resp.hovered() {
                                    CARD_BG
                                } else {
                                    Color32::from_rgb(28, 28, 33)
                                },
                            );
                            p.rect_stroke(rect, Rounding::same(10.0), Stroke::new(1.0_f32, BORDER));
                            let m = rect.shrink(14.0);
                            p.text(
                                m.left_top(),
                                egui::Align2::LEFT_TOP,
                                *label,
                                FontId::proportional(14.0),
                                TEXT,
                            );
                            p.text(
                                m.right_top(),
                                egui::Align2::RIGHT_TOP,
                                thousands(*n),
                                FontId::proportional(20.0),
                                Color32::WHITE,
                            );
                            let track = Rect::from_min_size(
                                pos2(m.min.x, m.max.y - 22.0),
                                vec2(m.width(), 4.0),
                            );
                            p.rect_filled(
                                track,
                                Rounding::same(2.0),
                                Color32::from_rgb(42, 42, 49),
                            );
                            let fill_w = (track.width() * *n as f32 / max_n as f32).max(4.0);
                            p.rect_filled(
                                Rect::from_min_size(track.min, vec2(fill_w, 4.0)),
                                Rounding::same(2.0),
                                ACCENT,
                            );
                            p.text(
                                m.left_bottom(),
                                egui::Align2::LEFT_BOTTOM,
                                format!(
                                    "{:.1}% of locker",
                                    *n as f32 * 100.0 / ix.total.max(1) as f32
                                ),
                                FontId::proportional(11.0),
                                MUTED,
                            );
                            if resp
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                self.f = Filters {
                                    typ: Some((*key).to_string()),
                                    ..Default::default()
                                };
                                self.view = View::Grid;
                            }
                        }
                    });
                }

                // --- recently added
                ui.add_space(18.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Recently added")
                            .size(16.0)
                            .strong()
                            .color(TEXT),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.link("See all, newest first").clicked() {
                            self.f = Filters::default();
                            self.sort = Sort::Newest;
                            self.view = View::Grid;
                        }
                    });
                });
                ui.add_space(8.0);
                let cols = (((avail + gap) / (124.0 + gap)).floor() as usize).max(1);
                let col_w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).floor();
                ui.horizontal(|ui| {
                    for &i in ix.newest.iter().take(cols) {
                        if draw_card(ui, &l.items[i], col_w, col_w + 44.0, false) {
                            self.selected = Some(i);
                            self.view = View::Grid;
                        }
                    }
                });
                ui.add_space(16.0);
            });
    }
}

// ---------------------------------------------------------------------------
// App loop
// ---------------------------------------------------------------------------

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(err) = &self.error {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| {
                    ui.heading("Couldn't load the locker");
                    ui.add_space(8.0);
                    ui.label(RichText::new(err).color(MUTED));
                });
            });
            return;
        }
        let Some((l, ix)) = &self.data else { return };
        let st = &mut self.st;

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            st.selected = None;
        }

        st.top_bar(ctx, l, ix);
        resize_grip(ctx);

        if st.view == View::Overview {
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::none()
                        .fill(BG)
                        .inner_margin(Margin::symmetric(28.0, 8.0)),
                )
                .show(ctx, |ui| st.overview(ui, l, ix));
            return;
        }

        let list = filtered(l, &st.f, st.sort);
        st.status_bar(ctx, list.len(), ix);
        st.sidebar(ctx, ix);
        st.detail_panel(ctx, l);
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(BG)
                    .inner_margin(Margin::same(16.0)),
            )
            .show(ctx, |ui| match st.view {
                View::Grid => st.grid_view(ui, l, &list),
                View::List => st.list_view(ui, l, &list),
                View::Overview => {}
            });
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 840.0])
            .with_min_inner_size([760.0, 480.0])
            .with_decorations(false)
            .with_resizable(true)
            .with_title("FN Locker Display"),
        ..Default::default()
    };
    eframe::run_native(
        "FN Locker Display",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
