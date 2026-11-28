// FN Locker Display — browse your Fortnite locker (egui).
// Layout: icon rail · category tabs + rarity tile grid · details panel.
// Only on-screen rows request their images, so 2000+ items stay smooth.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{
    self, pos2, vec2, Align, Color32, FontId, Layout, Margin, Rect, RichText, Rounding, Sense,
    Stroke, Vec2,
};
use egui_extras::{Column, TableBuilder};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// mimalloc hands freed memory back to Windows promptly (the default
/// allocator tends to keep it), so RAM actually drops after a big export.
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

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
        self.images.small_icon.as_deref().or(self.images.icon.as_deref())
    }
    fn big_url(&self) -> Option<&str> {
        self.images
            .icon
            .as_deref()
            .or(self.images.featured.as_deref())
            .or(self.images.small_icon.as_deref())
    }
    fn added_date(&self) -> &str {
        self.added.as_deref().map(|s| &s[..s.len().min(10)]).unwrap_or("")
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

// (json key, plural label, singular label)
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

/// Canonical rarity key: lowercase letters/digits only, with known aliases
/// folded together ("Gaming Legends" → "gaminglegends", "IconSeries" → "icon").
fn rarity_key(r: &str) -> String {
    let k: String = r
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase();
    match k.as_str() {
        "icseries" | "iconseries" => "icon".into(),
        "gaming" => "gaminglegends".into(),
        "crewseries" | "fortnitecrew" => "crew".into(),
        "mercedesbenz" => "mercedes".into(),
        "starwarsseries" => "starwars".into(),
        _ => k,
    }
}

fn rarity_color(r: &str) -> Color32 {
    let rgb = |r, g, b| Color32::from_rgb(r, g, b);
    match rarity_key(r).as_str() {
        // series
        "crew" => rgb(104, 96, 214),
        "gaminglegends" => rgb(124, 58, 190),
        "icon" => rgb(47, 201, 192),
        "dc" => rgb(52, 98, 200),
        "marvel" => rgb(212, 44, 44),
        "starwars" => rgb(40, 54, 96),
        "frozen" => rgb(140, 200, 240),
        "lava" => rgb(226, 112, 40),
        "dark" => rgb(150, 30, 160),
        "shadow" => rgb(70, 70, 78),
        "slurp" => rgb(36, 140, 225),
        "golden" => rgb(200, 150, 50),
        // rarities
        "mythic" => rgb(242, 214, 63),
        "legendary" => rgb(232, 134, 44),
        "epic" => rgb(162, 79, 214),
        "rare" => rgb(58, 142, 230),
        "uncommon" => rgb(105, 187, 30),
        "common" => rgb(150, 155, 160),
        // brands
        "adidas" => rgb(196, 204, 218),
        "alanwalker" => rgb(64, 112, 190),
        "astonmartin" => rgb(24, 128, 104),
        "bmw" => rgb(28, 84, 200),
        "bugatti" => rgb(190, 44, 64),
        "chevrolet" => rgb(214, 172, 76),
        "chrysler" => rgb(32, 52, 104),
        "defender" => rgb(32, 98, 66),
        "dodge" => rgb(212, 88, 88),
        "ferrari" => rgb(240, 84, 52),
        "ford" => rgb(24, 40, 120),
        "hyundai" => rgb(30, 52, 104),
        "jeep" => rgb(116, 144, 84),
        "lamborghini" => rgb(112, 44, 184),
        "maserati" => rgb(30, 56, 108),
        "mercedes" => rgb(30, 30, 36),
        "mclaren" => rgb(170, 62, 30),
        "nissan" => rgb(24, 44, 96),
        "pontiac" => rgb(160, 42, 46),
        "porsche" => rgb(204, 172, 104),
        "puma" => rgb(240, 64, 76),
        "ram" => rgb(204, 56, 52),
        "rivian" => rgb(214, 162, 44),
        "tesla" => rgb(152, 152, 158),
        _ => rgb(120, 125, 132),
    }
}

fn rarity_label(r: &str) -> String {
    match rarity_key(r).as_str() {
        "icon" => "Icon Series".into(),
        "dc" => "DC".into(),
        "gaminglegends" => "Gaming Legends".into(),
        "starwars" => "Star Wars".into(),
        "alanwalker" => "Alan Walker".into(),
        "astonmartin" => "Aston Martin".into(),
        "bmw" => "BMW".into(),
        "mclaren" => "McLaren".into(),
        "ram" => "RAM".into(),
        _ => cap_first(r),
    }
}

/// Locker order: series, then rarities, then brand collabs. Every rarity has
/// its own slot, so each always forms one group. (Mythic isn't in the in-game
/// list; it sits just above Legendary.)
const RARITY_ORDER: &[&str] = &[
    // series
    "crew", "gaminglegends", "icon", "dc", "marvel", "starwars", "frozen", "lava", "dark",
    "shadow", "slurp", "golden",
    // rarities
    "mythic", "legendary", "epic", "rare", "uncommon", "common",
    // brands
    "adidas", "alanwalker", "astonmartin", "bmw", "bugatti", "chevrolet", "chrysler",
    "defender", "dodge", "ferrari", "ford", "hyundai", "jeep", "lamborghini", "maserati",
    "mercedes", "mclaren", "nissan", "pontiac", "porsche", "puma", "ram", "rivian", "tesla",
];

fn rarity_rank(r: &str) -> u8 {
    let k = rarity_key(r);
    RARITY_ORDER
        .iter()
        .position(|x| *x == k)
        .unwrap_or(RARITY_ORDER.len()) as u8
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

fn shade(c: Color32, k: f32) -> Color32 {
    let f = |x: u8| (x as f32 * k).clamp(0.0, 255.0) as u8;
    Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()))
}

fn lerp_c(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()), f(a.a(), b.a()))
}

fn scale_rect(r: Rect, s: f32) -> Rect {
    Rect::from_center_size(r.center(), r.size() * s)
}

// ---------------------------------------------------------------------------
// Theme
// ---------------------------------------------------------------------------

const BG: Color32 = Color32::from_rgb(18, 19, 24);
const RAIL: Color32 = Color32::from_rgb(12, 13, 17);
const PANEL: Color32 = Color32::from_rgb(23, 25, 32);
const CARD: Color32 = Color32::from_rgb(28, 30, 38);
const BORDER: Color32 = Color32::from_rgb(38, 40, 51);
const ACCENT: Color32 = Color32::from_rgb(77, 163, 255);
const ON_ACCENT: Color32 = Color32::from_rgb(13, 20, 32);
const TEXT: Color32 = Color32::from_rgb(232, 232, 236);
const MUTED: Color32 = Color32::from_rgb(139, 142, 154);

// Lucide icons (https://lucide.dev, ISC license — see assets/LUCIDE-LICENSE.txt),
// drawn as glyphs from the bundled assets/lucide.ttf.
const I_HOME: &str = "\u{e0f5}";
const I_GRID: &str = "\u{e0ff}";
const I_LIST: &str = "\u{e106}";
const I_MIN: &str = "\u{e11c}";
const I_MAX: &str = "\u{e167}";
const I_CLOSE: &str = "\u{e1b2}";
const I_EXPORT: &str = "\u{e53c}";
const I_COPY: &str = "\u{e09e}";
const I_OPEN: &str = "\u{e0b9}";
const I_PREV: &str = "\u{e06e}";
const I_NEXT: &str = "\u{e06f}";
const I_SAVE: &str = "\u{e0b2}";
const I_FOLDER: &str = "\u{e247}";
const I_EMPTY: &str = "\u{e4ad}";
const I_ZOOM_IN: &str = "\u{e1b6}";
const I_ZOOM_OUT: &str = "\u{e1b7}";
const I_FIT: &str = "\u{e257}";
const I_IMAGE: &str = "\u{e0f6}";

/// System UI font (if found) + the Lucide icon font as a fallback, so icon
/// glyphs can be mixed into any text.
fn install_fonts(ctx: &egui::Context) {
    const CANDIDATES: &[&str] = &[
        "C:/Windows/Fonts/segoeui.ttf",
        "/System/Library/Fonts/SFNS.ttf",
        "/Library/Fonts/Arial.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
    ];
    let mut fonts = egui::FontDefinitions::default();
    if let Some(bytes) = CANDIDATES.iter().find_map(|p| std::fs::read(p).ok()) {
        fonts
            .font_data
            .insert("ui".to_owned(), egui::FontData::from_owned(bytes));
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .insert(0, "ui".to_owned());
    }
    fonts.font_data.insert(
        "lucide".to_owned(),
        egui::FontData::from_static(include_bytes!("../assets/lucide.ttf")),
    );
    for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts.families.entry(fam).or_default().push("lucide".to_owned());
    }
    ctx.set_fonts(fonts);
}

// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------

#[derive(PartialEq, Clone, Copy)]
enum View {
    Overview,
    Locker,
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

struct Index {
    types: Vec<(&'static str, &'static str, usize)>,
    rarities: Vec<String>,
    seasons: Vec<String>,
    newest: Vec<usize>,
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
        !self.search.is_empty() || self.rarity.is_some() || self.season.is_some()
    }
}

struct State {
    view: View,
    sort: Sort,
    f: Filters,
    selected: Option<usize>,
    /// Last selected item, kept so the panel can slide out showing it.
    last_selected: Option<usize>,
    /// Scroll the grid/list to the selection on the next frame (set when the
    /// selection comes from outside the grid, e.g. the Overview page).
    scroll_to_sel: bool,
    export_open: bool,
    per_image: usize,
    export_by_rarity: bool,
    /// Date and owner strip at the bottom of each exported image.
    export_footer: bool,
    export_job: Option<ExportJob>,
    autostart_export: bool,
    /// When the export settings last changed (for debouncing re-renders).
    export_pending: Option<f64>,
    /// Where the export window opens (set once per open, so it isn't pinned).
    export_vp_rect: Option<Rect>,
    export_focus_frames: u8,
    export_shot: Option<Shot>,
}

/// Optional self-screenshot (FNLD_SHOT=path.png) used to produce previews.
struct Shot {
    path: String,
    delay: f64,
    requested: bool,
}

struct App {
    data: Option<(Locker, Index)>,
    error: Option<String>,
    st: State,
    shot: Option<Shot>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        install_fonts(&cc.egui_ctx);

        let mut v = egui::Visuals::dark();
        v.panel_fill = BG;
        v.window_fill = PANEL;
        v.extreme_bg_color = CARD;
        v.selection.bg_fill = Color32::from_rgb(47, 74, 112);
        v.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
        v.widgets.inactive.weak_bg_fill = CARD;
        v.widgets.inactive.bg_stroke = Stroke::NONE;
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(36, 38, 48);
        v.widgets.active.weak_bg_fill = Color32::from_rgb(44, 46, 58);
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
            w.rounding = Rounding::same(6.0);
        }
        cc.egui_ctx.set_visuals(v);

        let path = std::env::args()
            .nth(1)
            .filter(|a| !a.starts_with("--"))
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

        // Optional start state (handy for previews/screenshots).
        let view = match std::env::var("FNLD_VIEW").as_deref() {
            Ok("locker") => View::Locker,
            Ok("list") => View::List,
            _ => View::Overview,
        };
        let mut f = Filters::default();
        if let Ok(t) = std::env::var("FNLD_TAB") {
            f.typ = Some(t);
        }
        let selected = std::env::var("FNLD_SELECT").ok().and_then(|n| {
            data.as_ref()
                .and_then(|(l, _)| l.items.iter().position(|i| i.name == n))
        });
        let shot = std::env::var("FNLD_SHOT").ok().map(|path| Shot {
            path,
            delay: std::env::var("FNLD_SHOT_DELAY")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(10.0),
            requested: false,
        });

        Self {
            data,
            error,
            st: State {
                view,
                sort: Sort::Type,
                f,
                selected,
                last_selected: selected,
                scroll_to_sel: selected.is_some(),
                export_open: false,
                per_image: 100,
                export_by_rarity: true,
                export_footer: std::env::var("FNLD_EXPORT_NO_FOOTER").is_err(),
                export_job: None,
                autostart_export: std::env::var("FNLD_EXPORT_OPEN").is_ok()
                    || std::env::var("FNLD_EXPORT_PREVIEW").is_ok(),
                export_pending: None,
                export_vp_rect: None,
                export_focus_frames: 0,
                export_shot: std::env::var("FNLD_SHOT_EXPORT").ok().map(|path| Shot {
                    path,
                    delay: std::env::var("FNLD_SHOT_EXPORT_DELAY")
                        .ok()
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(10.0),
                    requested: false,
                }),
            },
            shot,
        }
    }

    fn handle_shot(&mut self, ctx: &egui::Context) {
        run_shot(ctx, &mut self.shot, true);
    }
}

/// Self-screenshot of the window `ctx` belongs to (used to make previews).
fn run_shot(ctx: &egui::Context, slot: &mut Option<Shot>, close_when_done: bool) {
    let Some(shot) = slot.as_mut() else { return };
    ctx.request_repaint();
    if !shot.requested && ctx.input(|i| i.time) > shot.delay {
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
        shot.requested = true;
    }
    let img = ctx.input(|i| {
        i.raw.events.iter().find_map(|e| match e {
            egui::Event::Screenshot { image, .. } => Some(image.clone()),
            _ => None,
        })
    });
    if let Some(img) = img {
        let [w, h] = img.size;
        let mut buf = Vec::with_capacity(w * h * 4);
        for c in &img.pixels {
            buf.extend_from_slice(&c.to_srgba_unmultiplied());
        }
        let _ = image::save_buffer(&shot.path, &buf, w as u32, h as u32, image::ColorType::Rgba8);
        if close_when_done {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        *slot = None;
    }
}

// ---------------------------------------------------------------------------
// Painting helpers
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Icon memory: egui keeps every image it has ever shown (file bytes, decoded
// pixels and a GPU texture). We note when each icon was last on screen and
// release the ones that haven't been seen for a while; scrolling back simply
// reloads them.
// ---------------------------------------------------------------------------

const ICON_KEEP_SECS: f64 = 30.0;
const ICON_SWEEP_SECS: f64 = 5.0;

thread_local! {
    static ICON_SEEN: std::cell::RefCell<std::collections::HashMap<String, f64>> =
        std::cell::RefCell::default();
}

fn mark_seen(ctx: &egui::Context, uri: &str) {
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
fn sweep_icons(ctx: &egui::Context) {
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
    // Keep sweeping even while the app is idle.
    if any_left {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(ICON_SWEEP_SECS));
    }
}

/// In-game style rarity backdrop: vertical gradient, bright top to dark bottom.
fn rarity_bg(p: &egui::Painter, r: Rect, rarity: &str) {
    let c = rarity_color(rarity);
    let top = shade(c, 0.9);
    let bot = shade(c, 0.36);
    let mut m = egui::Mesh::default();
    m.colored_vertex(r.left_top(), top);
    m.colored_vertex(r.right_top(), top);
    m.colored_vertex(r.right_bottom(), bot);
    m.colored_vertex(r.left_bottom(), bot);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(m));
}

#[derive(Clone, Copy)]
enum WinBtn {
    Min,
    Max,
    Close,
}

/// Minimize / maximize / close button; returns true when clicked (the caller
/// decides what it does, so the same button works in any window).
fn win_button(ui: &mut egui::Ui, kind: WinBtn) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(40.0, 30.0), Sense::click());
    let h = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.1);
    {
        let p = ui.painter();
        if h > 0.01 {
            let bg = match kind {
                WinBtn::Close => Color32::from_rgb(196, 43, 43),
                _ => Color32::from_rgb(40, 42, 52),
            };
            p.rect_filled(rect, Rounding::same(4.0), tint(bg, (h * 255.0) as u8));
        }
        let col = lerp_c(Color32::from_rgb(150, 152, 162), Color32::WHITE, h);
        let glyph = match kind {
            WinBtn::Min => I_MIN,
            WinBtn::Max => I_MAX,
            WinBtn::Close => I_CLOSE,
        };
        p.text(rect.center(), egui::Align2::CENTER_CENTER, glyph, FontId::proportional(15.0), col);
    }
    resp.clicked()
}

fn resize_grip(ctx: &egui::Context, salt: &str) {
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
                    Stroke::new(1.0_f32, Color32::from_rgb(70, 72, 84)),
                );
            }
            if resp.drag_started() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::BeginResize(
                    egui::ResizeDirection::SouthEast,
                ));
            }
        });
}

// ---------------------------------------------------------------------------
// Widgets
// ---------------------------------------------------------------------------

fn rail_item(ui: &mut egui::Ui, selected: bool, icon: &str, tip: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(56.0, 48.0), Sense::click());
    let hov = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
    let sel = ui.ctx().animate_bool_with_time(resp.id.with("s"), selected, 0.16);
    let p = ui.painter();
    let sq = Rect::from_center_size(rect.center(), Vec2::splat(38.0));
    let a = hov.max(sel);
    if a > 0.01 {
        let bg = lerp_c(Color32::from_rgb(30, 32, 40), Color32::from_rgb(26, 42, 64), sel);
        p.rect_filled(sq, Rounding::same(9.0), tint(bg, (a * 255.0) as u8));
    }
    if sel > 0.01 {
        let bar = Rect::from_center_size(pos2(rect.min.x + 1.5, rect.center().y), vec2(3.0, 22.0 * sel));
        p.rect_filled(bar, Rounding::same(2.0), ACCENT);
    }
    let col = lerp_c(
        lerp_c(Color32::from_rgb(107, 110, 122), Color32::from_rgb(205, 207, 215), hov),
        ACCENT,
        sel,
    );
    p.text(rect.center(), egui::Align2::CENTER_CENTER, icon, FontId::proportional(20.0), col);
    resp.on_hover_text(tip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// Category tab: eased colour + an underline that grows from the centre.
fn tab(ui: &mut egui::Ui, selected: bool, label: &str) -> bool {
    let font = FontId::proportional(13.0);
    let tw = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE)
        .size()
        .x;
    let (rect, resp) = ui.allocate_exact_size(vec2(tw + 16.0, 40.0), Sense::click());
    let hov = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
    let sel = ui.ctx().animate_bool_with_time(resp.id.with("s"), selected, 0.16);
    let p = ui.painter();
    let col = lerp_c(MUTED, Color32::WHITE, (hov * 0.55 + sel).min(1.0));
    p.text(rect.center() - vec2(0.0, 1.0), egui::Align2::CENTER_CENTER, label, font, col);
    let uw = (tw + 6.0) * sel;
    if uw > 0.5 {
        let y = rect.bottom() - 2.0;
        p.rect_filled(
            Rect::from_min_max(pos2(rect.center().x - uw / 2.0, y), pos2(rect.center().x + uw / 2.0, y + 2.0)),
            Rounding::same(1.0),
            ACCENT,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn pill(ui: &mut egui::Ui, text: &str, fill: Color32, fg: Color32) {
    egui::Frame::none()
        .fill(fill)
        .rounding(Rounding::same(4.0))
        .inner_margin(Margin::symmetric(8.0, 3.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.5).strong().color(fg));
        });
}

/// Square rarity tile with the icon and a name band. Returns true when clicked.
fn draw_tile(ui: &mut egui::Ui, it: &Item, size: f32, selected: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    if !ui.is_rect_visible(rect) {
        return false;
    }
    let id = egui::Id::new(("tile", it.template_id.as_str()));
    let hov = ui.ctx().animate_bool_with_time(id.with("h"), resp.hovered(), 0.12);
    let sel = ui.ctx().animate_bool_with_time(id.with("s"), selected, 0.14);
    let press = ui
        .ctx()
        .animate_bool_with_time(id.with("p"), resp.is_pointer_button_down_on(), 0.07);
    let lift = 3.0 * hov * (1.0 - press);
    let draw = scale_rect(rect.translate(vec2(0.0, -lift)), 1.0 - 0.03 * press);

    let p = ui.painter_at(draw.expand(5.0));
    if hov > 0.01 {
        p.rect_filled(
            draw.translate(vec2(0.0, 3.0)),
            Rounding::ZERO,
            Color32::from_black_alpha((90.0 * hov) as u8),
        );
    }
    rarity_bg(&p, draw, &it.rarity);
    if let Some(u) = it.small_url() {
        mark_seen(ui.ctx(), u);
        // paint_at draws without reserving layout space, so the hover lift and
        // press scale never resize the row (ui.put would).
        egui::Image::new(u)
            .maintain_aspect_ratio(true)
            .fit_to_exact_size(draw.size())
            .show_loading_spinner(false)
            .paint_at(ui, draw);
    }
    let band = Rect::from_min_max(pos2(draw.min.x, draw.max.y - 20.0), draw.max);
    p.rect_filled(band, Rounding::ZERO, Color32::from_black_alpha(150));
    let max_chars = (((size - 10.0) / 6.6) as usize).max(4);
    p.text(
        pos2(band.min.x + 6.0, band.center().y),
        egui::Align2::LEFT_CENTER,
        short(&it.name, max_chars),
        FontId::proportional(11.5),
        Color32::WHITE,
    );
    let edge = hov.max(sel);
    if edge > 0.01 {
        let base = lerp_c(Color32::from_gray(210), ACCENT, sel);
        p.rect_stroke(draw, Rounding::ZERO, Stroke::new(1.0 + sel, tint(base, (edge * 255.0) as u8)));
    }
    let mut tip = format!("{}  ·  {}", it.name, rarity_label(&it.rarity));
    if !it.season.is_empty() {
        tip.push_str(&format!("\n{}", it.season));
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
        Sort::Type => {}
        Sort::Name => v.sort_by_cached_key(|&i| items[i].name.to_lowercase()),
        Sort::Rarity => v.sort_by(|&a, &b| {
            rarity_rank(&items[a].rarity)
                .cmp(&rarity_rank(&items[b].rarity))
                .then(items[a].rarity.cmp(&items[b].rarity))
                .then(items[a].name.to_lowercase().cmp(&items[b].name.to_lowercase()))
        }),
        Sort::Newest => v.sort_by(|&a, &b| items[b].added.cmp(&items[a].added)),
        Sort::Oldest => v.sort_by(|&a, &b| items[a].added.cmp(&items[b].added)),
    }
    v
}

// ---------------------------------------------------------------------------
// Panels
// ---------------------------------------------------------------------------

fn title_bar(ctx: &egui::Context, l: &Locker, ix: &Index) {
    egui::TopBottomPanel::top("title")
        .exact_height(40.0)
        .frame(egui::Frame::none().fill(RAIL).inner_margin(Margin {
            left: 16.0,
            right: 0.0,
            top: 0.0,
            bottom: 0.0,
        }))
        .show(ctx, |ui| {
            let bar = ui.interact(ui.max_rect(), egui::Id::new("title_drag"), Sense::click_and_drag());
            if bar.drag_started_by(egui::PointerButton::Primary) {
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            if bar.double_clicked_by(egui::PointerButton::Primary) {
                let m = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!m));
            }
            ui.horizontal_centered(|ui| {
                ui.label(RichText::new("FN Locker Display").size(12.5).color(MUTED));
                ui.label(RichText::new("·").size(12.5).color(Color32::from_rgb(70, 72, 84)));
                ui.label(
                    RichText::new(format!("{}'s Locker", l.display_name))
                        .size(13.0)
                        .strong()
                        .color(TEXT),
                );
                ui.label(
                    RichText::new(format!("{} cosmetics", thousands(ix.total)))
                        .size(12.5)
                        .color(MUTED),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    if win_button(ui, WinBtn::Close) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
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
}

impl State {
    fn rail(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("rail")
            .exact_width(56.0)
            .resizable(false)
            .frame(egui::Frame::none().fill(RAIL).inner_margin(Margin::symmetric(0.0, 8.0)))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                if rail_item(ui, self.view == View::Overview, I_HOME, "Overview") {
                    self.view = View::Overview;
                }
                if rail_item(ui, self.view == View::Locker, I_GRID, "Locker") {
                    self.view = View::Locker;
                }
                if rail_item(ui, self.view == View::List, I_LIST, "List") {
                    self.view = View::List;
                }
            });
    }

    fn status_bar(&self, ctx: &egui::Context, shown: usize, ix: &Index) {
        egui::TopBottomPanel::bottom("status")
            .exact_height(26.0)
            .frame(egui::Frame::none().fill(RAIL).inner_margin(Margin::symmetric(16.0, 0.0)))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(
                        RichText::new(format!("Showing {} of {}", thousands(shown), thousands(ix.total)))
                            .size(12.0)
                            .color(MUTED),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(14.0);
                        ui.label(
                            RichText::new(format!("Sorted by {}", self.sort.label()))
                                .size(12.0)
                                .color(MUTED),
                        );
                    });
                });
            });
    }

    /// Details panel: only shown while something is selected. It slides in and
    /// out; while sliding out it keeps showing the last item.
    fn details(&mut self, ctx: &egui::Context, l: &Locker) {
        if self.selected.is_some() {
            self.last_selected = self.selected;
        }
        let shown = self.selected.or(self.last_selected);
        egui::SidePanel::right("details")
            .exact_width(300.0)
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(PANEL)
                    .inner_margin(Margin::same(16.0))
                    .stroke(Stroke::new(1.0_f32, BORDER)),
            )
            .show_animated(ctx, self.selected.is_some(), |ui| {
                let Some(it) = shown.and_then(|i| l.items.get(i)) else {
                    return;
                };
                let w = ui.available_width();
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(w), Sense::hover());
                rarity_bg(&ui.painter_at(rect), rect, &it.rarity);
                if let Some(u) = it.big_url() {
                    mark_seen(ui.ctx(), u);
                    ui.put(
                        rect,
                        egui::Image::new(u)
                            .maintain_aspect_ratio(true)
                            .fit_to_exact_size(rect.size())
                            .show_loading_spinner(false),
                    );
                }
                // Close button over the image's top-right corner.
                let cr = Rect::from_center_size(rect.right_top() + vec2(-20.0, 20.0), Vec2::splat(28.0));
                let close = ui
                    .interact(cr, egui::Id::new("details_close"), Sense::click())
                    .on_hover_text("Close (Esc)")
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                let h = ui.ctx().animate_bool_with_time(close.id.with("h"), close.hovered(), 0.1);
                ui.painter()
                    .circle_filled(cr.center(), 14.0, Color32::from_black_alpha((110.0 + 80.0 * h) as u8));
                ui.painter().text(
                    cr.center(),
                    egui::Align2::CENTER_CENTER,
                    I_CLOSE,
                    FontId::proportional(15.0),
                    lerp_c(Color32::from_gray(215), Color32::WHITE, h),
                );
                if close.clicked() {
                    self.selected = None;
                }
                ui.add_space(14.0);
                ui.label(RichText::new(&it.name).size(22.0).strong().color(Color32::WHITE));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let rc = rarity_color(&it.rarity);
                    pill(ui, &rarity_label(&it.rarity), rc, shade(rc, 0.22));
                    pill(ui, type_singular(&it.typ), CARD, TEXT);
                });
                ui.add_space(14.0);
                egui::Grid::new("meta").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
                    let row = |ui: &mut egui::Ui, k: &str, v: &str| {
                        ui.label(RichText::new(k).color(MUTED));
                        ui.label(RichText::new(if v.is_empty() { "—" } else { v }).color(TEXT));
                        ui.end_row();
                    };
                    row(ui, "Season", &it.season);
                    row(ui, "Added", it.added_date());
                    ui.label(RichText::new("ID").color(MUTED));
                    ui.add(
                        egui::Label::new(RichText::new(&it.template_id).monospace().size(11.0).color(TEXT))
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
                                    RichText::new(format!("{I_COPY}  Copy ID")).strong().color(ON_ACCENT),
                                )
                                    .fill(ACCENT),
                            )
                            .clicked()
                        {
                            ui.ctx().copy_text(it.template_id.clone());
                        }
                        let img = it.big_url();
                        let open = ui.add_sized(
                            [half, 34.0],
                            egui::Button::new(RichText::new(format!("{I_OPEN}  Open image")).color(TEXT))
                                .fill(CARD)
                                .stroke(Stroke::new(1.0_f32, BORDER)),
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

    fn toolbar(&mut self, ui: &mut egui::Ui, ix: &Index) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.add(
                egui::TextEdit::singleline(&mut self.f.search)
                    .hint_text("Search name or ID")
                    .desired_width(240.0)
                    .margin(Margin::symmetric(10.0, 7.0)),
            );
            egui::ComboBox::from_id_salt("rarity")
                .selected_text(self.f.rarity.as_deref().map(rarity_label).unwrap_or("All rarities".into()))
                .width(140.0)
                .show_ui(ui, |ui| {
                    if ui.selectable_label(self.f.rarity.is_none(), "All rarities").clicked() {
                        self.f.rarity = None;
                    }
                    for r in &ix.rarities {
                        let sel = self.f.rarity.as_deref() == Some(r.as_str());
                        if ui.selectable_label(sel, rarity_label(r)).clicked() {
                            self.f.rarity = Some(r.clone());
                        }
                    }
                });
            egui::ComboBox::from_id_salt("season")
                .selected_text(self.f.season.as_deref().unwrap_or("All seasons"))
                .width(170.0)
                .show_ui(ui, |ui| {
                    if ui.selectable_label(self.f.season.is_none(), "All seasons").clicked() {
                        self.f.season = None;
                    }
                    for s in &ix.seasons {
                        let sel = self.f.season.as_deref() == Some(s.as_str());
                        if ui.selectable_label(sel, s).clicked() {
                            self.f.season = Some(s.clone());
                        }
                    }
                });
            egui::ComboBox::from_id_salt("sort")
                .selected_text(format!("Sort: {}", self.sort.label()))
                .width(120.0)
                .show_ui(ui, |ui| {
                    for s in [Sort::Type, Sort::Name, Sort::Rarity, Sort::Newest, Sort::Oldest] {
                        ui.selectable_value(&mut self.sort, s, s.label());
                    }
                });
            if self.f.any() && ui.link("Clear filters").clicked() {
                let typ = self.f.typ.take();
                self.f = Filters { typ, ..Default::default() };
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let b = ui.add(
                    egui::Button::new(RichText::new(format!("{I_EXPORT}  Export images")).color(TEXT))
                        .fill(CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER))
                        .min_size(vec2(0.0, 30.0)),
                );
                if b
                    .on_hover_text("Save the cosmetics shown here as locker images")
                    .clicked()
                {
                    self.export_open = true;
                }
            });
        });
    }

    fn tabs(&mut self, ui: &mut egui::Ui, ix: &Index) {
        egui::ScrollArea::horizontal()
            .id_salt("tabs")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    if tab(ui, self.f.typ.is_none(), "All") {
                        self.f.typ = None;
                    }
                    for (key, label, _) in &ix.types {
                        let sel = self.f.typ.as_deref() == Some(*key);
                        if tab(ui, sel, label) {
                            self.f.typ = Some((*key).to_string());
                        }
                    }
                });
            });
        let r = ui.min_rect();
        ui.painter().hline(r.x_range(), r.bottom(), Stroke::new(1.0_f32, BORDER));
    }

    fn empty_state(&mut self, ui: &mut egui::Ui) {
        ui.add_space(60.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(I_EMPTY).size(34.0).color(MUTED));
            ui.add_space(6.0);
            ui.label(RichText::new("No cosmetics match your filters").size(16.0).color(TEXT));
            ui.add_space(10.0);
            if ui.button("Clear filters").clicked() {
                self.f = Filters::default();
            }
        });
    }

    fn locker_view(&mut self, ui: &mut egui::Ui, l: &Locker, ix: &Index, list: &[usize]) {
        self.tabs(ui, ix);
        ui.add_space(12.0);
        self.toolbar(ui, ix);
        ui.add_space(12.0);
        if list.is_empty() {
            return self.empty_state(ui);
        }
        let gap = 8.0;
        let avail = ui.available_width();
        let cols = (((avail + gap) / (118.0 + gap)).floor() as usize).max(1);
        let size = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).floor();
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        let mut area = egui::ScrollArea::vertical().auto_shrink([false; 2]);
        if std::mem::take(&mut self.scroll_to_sel) {
            if let Some(pos) = self.selected.and_then(|s| list.iter().position(|&i| i == s)) {
                let row = (pos / cols) as f32;
                area = area.vertical_scroll_offset((row * (size + gap) - size).max(0.0));
            }
        }
        area.show_rows(ui, size, list.len().div_ceil(cols), |ui, range| {
                for r in range {
                    ui.horizontal(|ui| {
                        for &i in list.iter().skip(r * cols).take(cols) {
                            if draw_tile(ui, &l.items[i], size, self.selected == Some(i)) {
                                self.selected = Some(i);
                            }
                        }
                    });
                }
            });
    }

    fn header_cell(&mut self, ui: &mut egui::Ui, label: &str, sort: Sort) {
        let active = self.sort == sort || (sort == Sort::Newest && self.sort == Sort::Oldest);
        let txt = RichText::new(label)
            .size(11.5)
            .strong()
            .color(if active { Color32::WHITE } else { MUTED });
        let resp = ui
            .add(egui::Label::new(txt).sense(Sense::click()))
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            self.sort = match (sort, self.sort) {
                (Sort::Newest, Sort::Newest) => Sort::Oldest,
                (s, _) => s,
            };
        }
    }

    fn list_view(&mut self, ui: &mut egui::Ui, l: &Locker, ix: &Index, list: &[usize]) {
        self.tabs(ui, ix);
        ui.add_space(12.0);
        self.toolbar(ui, ix);
        ui.add_space(12.0);
        if list.is_empty() {
            return self.empty_state(ui);
        }
        let mut clicked: Option<usize> = None;
        let mut table = TableBuilder::new(ui)
            .striped(false)
            .resizable(false)
            .auto_shrink([false; 2])
            .sense(Sense::click())
            .cell_layout(Layout::left_to_right(Align::Center))
            .column(Column::exact(48.0))
            .column(Column::remainder().at_least(140.0))
            .column(Column::exact(110.0))
            .column(Column::exact(120.0))
            .column(Column::exact(150.0))
            .column(Column::exact(90.0));
        if std::mem::take(&mut self.scroll_to_sel) {
            if let Some(pos) = self.selected.and_then(|s| list.iter().position(|&i| i == s)) {
                table = table.scroll_to_row(pos, Some(Align::Center));
            }
        }
        table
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
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::hover());
                        rarity_bg(&ui.painter_at(rect), rect, &it.rarity);
                        if let Some(u) = it.small_url() {
                            mark_seen(ui.ctx(), u);
                            ui.put(
                                rect,
                                egui::Image::new(u).fit_to_exact_size(rect.size()).show_loading_spinner(false),
                            );
                        }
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
                        ui.add(egui::Label::new(RichText::new(type_singular(&it.typ)).color(MUTED)).selectable(false));
                    });
                    hit |= r.clicked();
                    let (_, r) = row.col(|ui| {
                        let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                        ui.painter().circle_filled(dot.center(), 4.0, rarity_color(&it.rarity));
                        ui.add(
                            egui::Label::new(RichText::new(rarity_label(&it.rarity)).color(TEXT))
                                .selectable(false),
                        );
                    });
                    hit |= r.clicked();
                    let (_, r) = row.col(|ui| {
                        ui.add(egui::Label::new(RichText::new(&it.season).color(MUTED)).selectable(false).truncate());
                    });
                    hit |= r.clicked();
                    let (_, r) = row.col(|ui| {
                        ui.add(
                            egui::Label::new(RichText::new(it.added_date()).monospace().size(12.0).color(MUTED))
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
            self.selected = Some(i);
        }
    }

    fn overview(&mut self, ui: &mut egui::Ui, l: &Locker, ix: &Index) {
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            ui.add_space(20.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Your locker").size(12.5).color(MUTED));
                    ui.label(
                        RichText::new(format!("{}'s Locker", l.display_name))
                            .size(30.0)
                            .strong()
                            .color(Color32::WHITE),
                    );
                    ui.label(
                        RichText::new(format!("{} cosmetics across {} types", thousands(ix.total), ix.types.len()))
                            .size(14.0)
                            .color(MUTED),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("  Browse locker  ").strong().color(ON_ACCENT))
                                .fill(ACCENT)
                                .min_size(vec2(0.0, 34.0)),
                        )
                        .clicked()
                    {
                        self.f = Filters::default();
                        self.view = View::Locker;
                    }
                });
            });
            ui.add_space(24.0);
            ui.label(RichText::new("By type").size(16.0).strong().color(TEXT));
            ui.add_space(10.0);

            let gap = 10.0;
            let avail = ui.available_width();
            let cols = (((avail + gap) / (190.0 + gap)).floor() as usize).max(1);
            let tile_w = (avail - gap * (cols as f32 - 1.0)) / cols as f32;
            let max_n = ix.types.iter().map(|t| t.2).max().unwrap_or(1).max(1);
            ui.spacing_mut().item_spacing = vec2(gap, gap);
            for chunk in ix.types.chunks(cols) {
                ui.horizontal(|ui| {
                    for (key, label, n) in chunk {
                        let (rect, resp) = ui.allocate_exact_size(vec2(tile_w, 88.0), Sense::click());
                        let hov = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
                        let press = ui
                            .ctx()
                            .animate_bool_with_time(resp.id.with("p"), resp.is_pointer_button_down_on(), 0.07);
                        let draw = scale_rect(rect.translate(vec2(0.0, -3.0 * hov * (1.0 - press))), 1.0 - 0.02 * press);
                        let p = ui.painter_at(draw.expand(4.0));
                        p.rect_filled(draw, Rounding::same(8.0), lerp_c(Color32::from_rgb(24, 26, 33), CARD, hov));
                        p.rect_stroke(
                            draw,
                            Rounding::same(8.0),
                            Stroke::new(1.0_f32, lerp_c(BORDER, Color32::from_rgb(64, 68, 84), hov)),
                        );
                        let m = draw.shrink(14.0);
                        p.text(m.left_top(), egui::Align2::LEFT_TOP, *label, FontId::proportional(14.0), TEXT);
                        p.text(
                            m.right_top(),
                            egui::Align2::RIGHT_TOP,
                            thousands(*n),
                            FontId::proportional(20.0),
                            Color32::WHITE,
                        );
                        let track = Rect::from_min_size(pos2(m.min.x, m.max.y - 20.0), vec2(m.width(), 4.0));
                        p.rect_filled(track, Rounding::same(2.0), Color32::from_rgb(38, 40, 51));
                        let fill_w = (track.width() * *n as f32 / max_n as f32).max(4.0);
                        p.rect_filled(Rect::from_min_size(track.min, vec2(fill_w, 4.0)), Rounding::same(2.0), ACCENT);
                        p.text(
                            m.left_bottom(),
                            egui::Align2::LEFT_BOTTOM,
                            format!("{:.1}% of locker", *n as f32 * 100.0 / ix.total.max(1) as f32),
                            FontId::proportional(11.0),
                            MUTED,
                        );
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            self.f = Filters { typ: Some((*key).to_string()), ..Default::default() };
                            self.view = View::Locker;
                        }
                    }
                });
            }

            ui.add_space(24.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Recently added").size(16.0).strong().color(TEXT));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.link("See all, newest first").clicked() {
                        self.f = Filters::default();
                        self.sort = Sort::Newest;
                        self.view = View::Locker;
                    }
                });
            });
            ui.add_space(10.0);
            let gap = 8.0;
            let cols = (((avail + gap) / (118.0 + gap)).floor() as usize).max(1);
            let size = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).floor();
            ui.spacing_mut().item_spacing = vec2(gap, gap);
            ui.horizontal(|ui| {
                for &i in ix.newest.iter().take(cols) {
                    if draw_tile(ui, &l.items[i], size, false) {
                        self.selected = Some(i);
                        self.scroll_to_sel = true;
                        self.view = View::Locker;
                    }
                }
            });
            ui.add_space(20.0);
        });
    }
}

// ---------------------------------------------------------------------------
// Export: render the shown cosmetics as locker images (PNG)
// ---------------------------------------------------------------------------

const TILE: u32 = 128;
const HEADER_H: u32 = 96;
const FOOTER_H: u32 = 40;
const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September",
    "October", "November", "December",
];

#[derive(Clone)]
struct ExportItem {
    template_id: String,
    name: String,
    rarity: String,
    url: Option<String>,
}

enum JobStatus {
    Downloading,
    Composing { page: usize, pages: usize },
    Ready(Vec<RenderedPage>),
    Failed(String),
}

/// A finished export image, kept compressed (about 1 MB instead of about
/// 7 MB of raw pixels). `preview` is the pixels for the on-screen preview; it's
/// handed to the GPU once and then dropped.
struct RenderedPage {
    png: Vec<u8>,
    size: [u32; 2],
    preview: Option<egui::ColorImage>,
}

/// (per image, order by rarity, show footer, hash of the exported list)
type ExportParams = (usize, bool, bool, u64);

struct ExportJob {
    params: ExportParams,
    cancel: Arc<AtomicBool>,
    progress: Arc<AtomicUsize>,
    total: usize,
    status: Arc<Mutex<JobStatus>>,
    title: String,
    textures: Vec<egui::TextureHandle>,
    sizes: Vec<[u32; 2]>,
    page: usize,
    /// The previous preview, shown dimmed while this one is being drawn.
    prev: Option<(Vec<egui::TextureHandle>, Vec<[u32; 2]>, usize)>,
    saved: Option<Result<(PathBuf, usize), String>>,
    /// Preview zoom (1 = fit), pan offset, and the shown zoom in % of real pixels.
    zoom: f32,
    pan: Vec2,
    zoom_pct: f32,
    /// Pointer is over the save buttons (reveals "Save current").
    save_hover: bool,
}

fn list_sig(list: &[usize]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    list.hash(&mut h);
    h.finish()
}

fn category_title(ix: &Index, typ: Option<&str>) -> String {
    typ.and_then(|k| ix.types.iter().find(|t| t.0 == k).map(|t| t.1.to_string()))
        .unwrap_or_else(|| "All cosmetics".to_string())
}

fn export_items(l: &Locker, list: &[usize], by_rarity: bool) -> Vec<ExportItem> {
    let mut idx = list.to_vec();
    if by_rarity {
        idx.sort_by(|&a, &b| {
            let (x, y) = (&l.items[a], &l.items[b]);
            rarity_rank(&x.rarity)
                .cmp(&rarity_rank(&y.rarity))
                .then(x.rarity.cmp(&y.rarity))
                .then(x.name.to_lowercase().cmp(&y.name.to_lowercase()))
        });
    }
    idx.iter()
        .map(|&i| {
            let it = &l.items[i];
            ExportItem {
                template_id: it.template_id.clone(),
                name: it.name.clone(),
                rarity: it.rarity.clone(),
                url: it.small_url().map(str::to_string),
            }
        })
        .collect()
}

fn load_bold_font() -> Option<ab_glyph::FontArc> {
    const CANDIDATES: &[&str] = &[
        "C:/Windows/Fonts/segoeuib.ttf",
        "C:/Windows/Fonts/arialbd.ttf",
        "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
    ];
    CANDIDATES.iter().find_map(|p| {
        std::fs::read(p)
            .ok()
            .and_then(|b| ab_glyph::FontArc::try_from_vec(b).ok())
    })
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

/// Icon for one item: disk cache first (cache/icons), then download.
fn fetch_icon(item: &ExportItem) -> Option<image::RgbaImage> {
    let cache = Path::new("cache/icons").join(format!("{}.png", slug(&item.template_id)));
    let bytes = match std::fs::read(&cache) {
        Ok(b) => b,
        Err(_) => {
            let url = item.url.as_ref()?;
            let resp = ureq::get(url)
                .timeout(std::time::Duration::from_secs(20))
                .call()
                .ok()?;
            let mut b = Vec::new();
            std::io::Read::read_to_end(&mut resp.into_reader(), &mut b).ok()?;
            let _ = std::fs::create_dir_all("cache/icons");
            let _ = std::fs::write(&cache, &b);
            b
        }
    };
    let img = image::load_from_memory(&bytes).ok()?;
    Some(img.resize(TILE, TILE, image::imageops::FilterType::Triangle).to_rgba8())
}

fn blend(img: &mut image::RgbaImage, x: i32, y: i32, c: [u8; 3], a: f32) {
    if x < 0 || y < 0 || x >= img.width() as i32 || y >= img.height() as i32 {
        return;
    }
    let a = a.clamp(0.0, 1.0);
    let p = img.get_pixel_mut(x as u32, y as u32);
    for k in 0..3 {
        p.0[k] = (p.0[k] as f32 * (1.0 - a) + c[k] as f32 * a).round() as u8;
    }
    p.0[3] = 255;
}

fn text_width(f: &ab_glyph::FontArc, s: &str, px: f32) -> f32 {
    use ab_glyph::{Font, ScaleFont};
    let sf = f.as_scaled(ab_glyph::PxScale::from(px));
    let mut w = 0.0;
    let mut prev = None;
    for c in s.chars() {
        let id = sf.glyph_id(c);
        if let Some(p) = prev {
            w += sf.kern(p, id);
        }
        w += sf.h_advance(id);
        prev = Some(id);
    }
    w
}

fn line_height(f: &ab_glyph::FontArc, px: f32) -> f32 {
    use ab_glyph::{Font, ScaleFont};
    let sf = f.as_scaled(ab_glyph::PxScale::from(px));
    sf.ascent() - sf.descent()
}

/// Draw text with its line box starting at `top`.
fn draw_text(img: &mut image::RgbaImage, f: &ab_glyph::FontArc, s: &str, x: f32, top: f32, px: f32, c: [u8; 3]) {
    use ab_glyph::{Font, ScaleFont};
    let scale = ab_glyph::PxScale::from(px);
    let sf = f.as_scaled(scale);
    let base = top + sf.ascent();
    let mut caret = x;
    let mut prev = None;
    for ch in s.chars() {
        let id = sf.glyph_id(ch);
        if let Some(p) = prev {
            caret += sf.kern(p, id);
        }
        let g = id.with_scale_and_position(scale, ab_glyph::point(caret, base));
        caret += sf.h_advance(id);
        prev = Some(id);
        if let Some(og) = f.outline_glyph(g) {
            let b = og.px_bounds();
            og.draw(|gx, gy, cov| {
                blend(img, b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32, c, cov);
            });
        }
    }
}

/// Shrink (then, if needed, truncate) a name so it fits `max_w`.
fn fit_name(f: &ab_glyph::FontArc, name: &str, max_w: f32) -> (String, f32) {
    let mut px = 15.0;
    while px > 8.5 && text_width(f, name, px) > max_w {
        px -= 0.5;
    }
    if text_width(f, name, px) > max_w {
        let mut chars: Vec<char> = name.chars().collect();
        while chars.len() > 2 {
            chars.pop();
            let t: String = chars.iter().collect::<String>().trim_end().to_string() + "..";
            if text_width(f, &t, px) <= max_w {
                return (t, px);
            }
        }
    }
    (name.to_string(), px)
}

/// (year, month, day, hour, minute, second) in UTC.
fn utc_now() -> (i64, u32, u32, u32, u32, u32) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (days, sod) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    (y, m as u32, d as u32, (sod / 3600) as u32, ((sod % 3600) / 60) as u32, (sod % 60) as u32)
}

#[allow(clippy::too_many_arguments)]
fn compose_page(
    items: &[ExportItem],
    icons: &[Option<image::RgbaImage>],
    font: Option<&ab_glyph::FontArc>,
    title: &str,
    total: usize,
    page: usize,
    pages: usize,
    when: &str,
    owner: &str,
    footer: bool,
) -> image::RgbaImage {
    let n = items.len() as u32;
    let cols = ((n as f32).sqrt().ceil() as u32).clamp(6, 24);
    let rows = n.div_ceil(cols).max(1);
    let footer_h = if footer { FOOTER_H } else { 0 };
    let (w, h) = (cols * TILE, HEADER_H + rows * TILE + footer_h);
    let mut img = image::RgbaImage::from_pixel(w, h, image::Rgba([11, 11, 14, 255]));

    if let Some(f) = font {
        draw_text(&mut img, f, &thousands(total), 16.0, 8.0, 48.0, [255, 255, 255]);
        draw_text(&mut img, f, title, 18.0, 58.0, 24.0, [200, 202, 210]);
        if pages > 1 {
            let s = format!("Page {page} of {pages}");
            let tw = text_width(f, &s, 20.0);
            draw_text(&mut img, f, &s, w as f32 - tw - 16.0, 36.0, 20.0, [150, 152, 162]);
        }
    }

    for (i, it) in items.iter().enumerate() {
        let (x, y) = ((i as u32 % cols) * TILE, HEADER_H + (i as u32 / cols) * TILE);
        let c = rarity_color(&it.rarity);
        let (top, bot) = (shade(c, 0.95), shade(c, 0.42));
        for yy in 0..TILE {
            let col = lerp_c(top, bot, yy as f32 / (TILE - 1) as f32);
            for xx in 0..TILE {
                img.put_pixel(x + xx, y + yy, image::Rgba([col.r(), col.g(), col.b(), 255]));
            }
        }
        if let Some(icon) = icons.get(i).and_then(|o| o.as_ref()) {
            let ox = x + (TILE - icon.width()) / 2;
            let oy = y + (TILE - icon.height()) / 2;
            image::imageops::overlay(&mut img, icon, ox as i64, oy as i64);
        }
        for yy in (TILE - 22)..TILE {
            for xx in 0..TILE {
                blend(&mut img, (x + xx) as i32, (y + yy) as i32, [0, 0, 0], 0.55);
            }
        }
        if let Some(f) = font {
            let (name, px) = fit_name(f, &it.name.to_uppercase(), (TILE - 8) as f32);
            let tw = text_width(f, &name, px);
            let tx = x as f32 + ((TILE as f32 - tw) / 2.0).max(4.0);
            let ty = (y + TILE - 22) as f32 + (22.0 - line_height(f, px)) / 2.0;
            draw_text(&mut img, f, &name, tx, ty, px, [255, 255, 255]);
        }
    }

    if let (true, Some(f)) = (footer, font) {
        let fy = (h - FOOTER_H) as f32 + 8.0;
        draw_text(&mut img, f, when, 14.0, fy, 20.0, [235, 235, 240]);
        let tw = text_width(f, owner, 16.0);
        draw_text(&mut img, f, owner, w as f32 - tw - 14.0, fy + 3.0, 16.0, [150, 152, 162]);
    }
    img
}

/// Load the icons for items[a..b] with 8 workers (disk cache, else download).
fn fetch_range(
    items: &Arc<Vec<ExportItem>>,
    a: usize,
    b: usize,
    progress: &Arc<AtomicUsize>,
    cancel: &Arc<AtomicBool>,
) -> Vec<Option<image::RgbaImage>> {
    let len = b - a;
    let icons: Arc<Mutex<Vec<Option<image::RgbaImage>>>> = Arc::new(Mutex::new(vec![None; len]));
    let next = Arc::new(AtomicUsize::new(0));
    let workers: Vec<_> = (0..8.min(len.max(1)))
        .map(|_| {
            let (items, icons, next, progress, cancel) = (
                items.clone(),
                icons.clone(),
                next.clone(),
                progress.clone(),
                cancel.clone(),
            );
            std::thread::spawn(move || loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= len || cancel.load(Ordering::Relaxed) {
                    break;
                }
                let img = fetch_icon(&items[a + i]);
                icons.lock().unwrap()[i] = img;
                progress.fetch_add(1, Ordering::Relaxed);
            })
        })
        .collect();
    for w in workers {
        let _ = w.join();
    }
    let out = std::mem::take(&mut *icons.lock().unwrap());
    out
}

/// Build the export images one at a time: load that image's icons, draw it,
/// compress it to PNG, then free the icons and pixels before the next one.
/// Peak memory is about one image's worth instead of the whole export.
#[allow(clippy::too_many_arguments)]
fn render_pages(
    items: Vec<ExportItem>,
    per_image: usize,
    footer: bool,
    title: &str,
    owner: &str,
    progress: &Arc<AtomicUsize>,
    status: &Arc<Mutex<JobStatus>>,
    cancel: &Arc<AtomicBool>,
    with_preview: bool,
) -> Result<Vec<RenderedPage>, String> {
    use image::ImageEncoder;
    let n = items.len();
    if n == 0 {
        return Err("Nothing to export.".into());
    }
    let items = Arc::new(items);
    let font = load_bold_font();
    let (y, mo, d, hh, mi, ss) = utc_now();
    let when = format!("{d} {} {y} {hh:02}:{mi:02}:{ss:02} UTC", MONTHS[(mo - 1) as usize]);
    let owner = format!("{owner}'s locker");
    let per = per_image.max(1);
    let pages = n.div_ceil(per);
    let mut out = Vec::with_capacity(pages);
    for p in 0..pages {
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled".into());
        }
        *status.lock().unwrap() = JobStatus::Composing { page: p + 1, pages };
        let (a, b) = (p * per, ((p + 1) * per).min(n));
        let icons = fetch_range(&items, a, b, progress, cancel);
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled".into());
        }
        let img = compose_page(
            &items[a..b],
            &icons,
            font.as_ref(),
            title,
            n,
            p + 1,
            pages,
            &when,
            &owner,
            footer,
        );
        drop(icons);
        let (w, h) = (img.width(), img.height());
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new_with_quality(
            &mut png,
            image::codecs::png::CompressionType::Fast,
            image::codecs::png::FilterType::Adaptive,
        )
        .write_image(img.as_raw(), w, h, image::ExtendedColorType::Rgba8)
        .map_err(|e| format!("Couldn't encode image {}: {e}", p + 1))?;
        let preview = with_preview.then(|| preview_image(&img));
        out.push(RenderedPage { png, size: [w, h], preview });
    }
    Ok(out)
}

/// Write the given (page number, PNG data) pairs to exports/<category>-<timestamp>/.
/// Files are numbered by page when the export has more than one image.
fn save_pages(pages: &[(usize, &[u8])], total: usize, title: &str) -> Result<(PathBuf, usize), String> {
    let (y, mo, d, hh, mi, ss) = utc_now();
    let name = slug(title);
    let dir = std::env::current_dir()
        .unwrap_or_default()
        .join("exports")
        .join(format!("{name}-{y:04}-{mo:02}-{d:02}_{hh:02}{mi:02}{ss:02}"));
    std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't create {}: {e}", dir.display()))?;
    for (num, png) in pages {
        let file = if total > 1 {
            dir.join(format!("{name}-{num}.png"))
        } else {
            dir.join(format!("{name}.png"))
        };
        std::fs::write(&file, png).map_err(|e| format!("Couldn't save {}: {e}", file.display()))?;
    }
    Ok((dir, pages.len()))
}

fn open_folder(dir: &Path) {
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer").arg(dir).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(dir).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
}

fn start_export(
    items: Vec<ExportItem>,
    params: ExportParams,
    title: String,
    owner: String,
) -> ExportJob {
    let progress = Arc::new(AtomicUsize::new(0));
    let status = Arc::new(Mutex::new(JobStatus::Downloading));
    let cancel = Arc::new(AtomicBool::new(false));
    let total = items.len();
    let (p2, s2, c2, t2) = (progress.clone(), status.clone(), cancel.clone(), title.clone());
    std::thread::spawn(move || {
        let res = render_pages(items, params.0, params.2, &t2, &owner, &p2, &s2, &c2, true);
        *s2.lock().unwrap() = match res {
            Ok(pages) => JobStatus::Ready(pages),
            Err(e) => JobStatus::Failed(e),
        };
    });
    ExportJob {
        params,
        cancel,
        progress,
        total,
        status,
        title,
        textures: Vec::new(),
        sizes: Vec::new(),
        page: 0,
        prev: None,
        saved: None,
        zoom: 1.0,
        pan: Vec2::ZERO,
        zoom_pct: 100.0,
        save_hover: false,
    }
}

/// Texture for the preview; very tall/wide pages are scaled down to stay
/// within GPU texture limits (the saved PNG keeps full resolution).
fn preview_image(img: &image::RgbaImage) -> egui::ColorImage {
    let max = 4096u32;
    let scaled;
    let src = if img.width() > max || img.height() > max {
        let s = max as f32 / img.width().max(img.height()) as f32;
        scaled = image::imageops::resize(
            img,
            ((img.width() as f32 * s) as u32).max(1),
            ((img.height() as f32 * s) as u32).max(1),
            image::imageops::FilterType::Triangle,
        );
        &scaled
    } else {
        img
    };
    egui::ColorImage::from_rgba_unmultiplied([src.width() as usize, src.height() as usize], src.as_raw())
}

/// Headless export:
/// `fn_locker_display --export <type|all> [--per N] [--json path] [--no-footer]`.
fn cli_export(args: &[String]) -> Option<i32> {
    let pos = args.iter().position(|a| a == "--export")?;
    let opt = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let typ = args.get(pos + 1).cloned().unwrap_or_else(|| "all".into());
    let per = opt("--per").and_then(|s| s.parse().ok()).unwrap_or(50);
    let json = opt("--json").unwrap_or_else(|| "cosmetics.json".into());
    let Some(l) = std::fs::read_to_string(&json)
        .ok()
        .and_then(|s| serde_json::from_str::<Locker>(&s).ok())
    else {
        eprintln!("Couldn't read {json}");
        return Some(1);
    };
    let ix = Index::build(&l);
    let f = Filters {
        typ: (typ != "all").then_some(typ),
        ..Default::default()
    };
    let list = filtered(&l, &f, Sort::Type);
    let title = category_title(&ix, f.typ.as_deref());
    let items = export_items(&l, &list, true);
    let progress = Arc::new(AtomicUsize::new(0));
    let status = Arc::new(Mutex::new(JobStatus::Downloading));
    let cancel = Arc::new(AtomicBool::new(false));
    let footer = !args.iter().any(|a| a == "--no-footer");
    let res = render_pages(items, per, footer, &title, &l.display_name, &progress, &status, &cancel, false)
        .and_then(|pages| {
            let all: Vec<(usize, &[u8])> =
                pages.iter().enumerate().map(|(i, p)| (i + 1, p.png.as_slice())).collect();
            save_pages(&all, pages.len(), &title)
        });
    match res {
        Ok((dir, n)) => {
            println!("Saved {n} image(s) to {}", dir.display());
            Some(0)
        }
        Err(e) => {
            eprintln!("{e}");
            Some(1)
        }
    }
}

impl State {
    /// Export runs in its own OS window (movable outside the app, even to
    /// another monitor): settings on top, a live preview below, Save at the
    /// bottom. Changing a setting (or the tab, filters or search behind it)
    /// re-renders the preview automatically.
    fn export_ui(&mut self, ctx: &egui::Context, l: &Locker, ix: &Index, list: &[usize]) {
        if std::mem::take(&mut self.autostart_export) {
            self.export_open = true;
        }
        if !self.export_open {
            if let Some(job) = self.export_job.take() {
                job.cancel.store(true, Ordering::Relaxed);
            }
            self.export_pending = None;
            self.export_vp_rect = None;
            return;
        }
        let title = category_title(ix, self.f.typ.as_deref());

        // Start (or restart, debounced) the render when the settings change.
        let params: ExportParams = (
            self.per_image.max(1),
            self.export_by_rarity,
            self.export_footer,
            list_sig(list),
        );
        let now = ctx.input(|i| i.time);
        let stale = self.export_job.as_ref().map_or(true, |j| j.params != params);
        if stale && !list.is_empty() {
            let since = *self.export_pending.get_or_insert(now);
            if self.export_job.is_none() || now - since > 0.35 {
                let prev = self.export_job.take().and_then(|old| {
                    old.cancel.store(true, Ordering::Relaxed);
                    if old.textures.is_empty() {
                        old.prev
                    } else {
                        Some((old.textures, old.sizes, old.page))
                    }
                });
                let items = export_items(l, list, self.export_by_rarity);
                let mut job = start_export(
                    items,
                    params,
                    title.clone(),
                    l.display_name.clone(),
                );
                job.prev = prev;
                self.export_job = Some(job);
                self.export_pending = None;
            } else {
                ctx.request_repaint();
            }
        } else if !stale {
            self.export_pending = None;
        }

        // Turn finished pages into textures (once per render). The preview
        // pixels are moved to the GPU and dropped; only the PNG data stays.
        if let Some(job) = self.export_job.as_mut() {
            let status = job.status.clone();
            let mut guard = status.lock().unwrap();
            match &mut *guard {
                JobStatus::Ready(pages) => {
                    if job.textures.is_empty() {
                        job.sizes = pages.iter().map(|p| p.size).collect();
                        job.textures = pages
                            .iter_mut()
                            .enumerate()
                            .map(|(i, p)| {
                                ctx.load_texture(
                                    format!("export-page-{i}"),
                                    p.preview.take().unwrap_or_default(),
                                    egui::TextureOptions::LINEAR,
                                )
                            })
                            .collect();
                        let keep = job.prev.as_ref().map_or(0, |p| p.2);
                        job.page = keep.min(job.textures.len().saturating_sub(1));
                        job.prev = None;
                    }
                }
                _ => ctx.request_repaint(),
            }
        }

        // First open: centre the export window over the app. The position is
        // only set once, so after that the window stays wherever you put it.
        if self.export_vp_rect.is_none() {
            // Bring it to the front for its first few frames (the OS window is
            // created during the first one).
            self.export_focus_frames = 3;
        }
        let rect = *self.export_vp_rect.get_or_insert_with(|| {
            let main = ctx.input(|i| i.viewport().outer_rect).unwrap_or(ctx.screen_rect());
            let size = vec2(
                (main.width() * 0.86).clamp(720.0, 1200.0),
                (main.height() * 0.9).clamp(480.0, 900.0),
            );
            Rect::from_center_size(main.center(), size)
        });
        let builder = egui::ViewportBuilder::default()
            .with_title(format!("Export images · {title}"))
            .with_position(rect.min)
            .with_inner_size(rect.size())
            .with_min_inner_size([680.0, 460.0])
            .with_decorations(false)
            .with_resizable(true)
            .with_active(true);

        let mut close = false;
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("export_window"),
            builder,
            |ctx, class| {
                if class == egui::ViewportClass::Embedded {
                    // No multi-window support here: fall back to an in-app window.
                    let mut open = true;
                    egui::Window::new(format!("{I_EXPORT}  Export images"))
                        .id(egui::Id::new("export_window_embedded"))
                        .collapsible(false)
                        .resizable(true)
                        .default_size(rect.size())
                        .open(&mut open)
                        .show(ctx, |ui| self.export_body(ui, &title, list));
                    close |= !open;
                    return;
                }
                if ctx.input(|i| i.viewport().close_requested()) {
                    close = true;
                }
                if self.export_focus_frames > 0 {
                    self.export_focus_frames -= 1;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                run_shot(ctx, &mut self.export_shot, false);

                egui::TopBottomPanel::top("export_title")
                    .exact_height(40.0)
                    .frame(egui::Frame::none().fill(RAIL).inner_margin(Margin {
                        left: 14.0,
                        right: 0.0,
                        top: 0.0,
                        bottom: 0.0,
                    }))
                    .show(ctx, |ui| {
                        let bar = ui.interact(
                            ui.max_rect(),
                            egui::Id::new("export_title_drag"),
                            Sense::click_and_drag(),
                        );
                        if bar.drag_started_by(egui::PointerButton::Primary) {
                            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                        }
                        if bar.double_clicked_by(egui::PointerButton::Primary) {
                            let m = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!m));
                        }
                        ui.horizontal_centered(|ui| {
                            ui.label(
                                RichText::new(format!("{I_EXPORT}  Export images"))
                                    .size(13.0)
                                    .strong()
                                    .color(TEXT),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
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
                egui::CentralPanel::default()
                    .frame(egui::Frame::none().fill(BG).inner_margin(Margin::same(14.0)))
                    .show(ctx, |ui| self.export_body(ui, &title, list));
                resize_grip(ctx, "export");
            },
        );
        if close {
            self.export_open = false;
        }
    }

    /// Settings row, page navigation, the preview image and the Save button.
    fn export_body(&mut self, ui: &mut egui::Ui, title: &str, list: &[usize]) {
        // --- settings
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!("{title}  ·  {} cosmetics", thousands(list.len())))
                    .size(15.0)
                    .strong()
                    .color(Color32::WHITE),
            );
            ui.separator();
            ui.label(RichText::new("Per image").color(MUTED));
            ui.add(egui::DragValue::new(&mut self.per_image).range(1..=5000).speed(1.0));
            for n in [25usize, 50, 100, 200] {
                if ui.selectable_label(self.per_image == n, n.to_string()).clicked() {
                    self.per_image = n;
                }
            }
            let all = list.len().max(1);
            if ui.selectable_label(self.per_image == all, "All").clicked() {
                self.per_image = all;
            }
            ui.separator();
            ui.checkbox(&mut self.export_by_rarity, "Order by rarity");
            ui.checkbox(&mut self.export_footer, "Footer")
                .on_hover_text("Date and locker name at the bottom of each image");
        });
        let count = list.len().div_ceil(self.per_image.max(1)).max(1);
        ui.label(
            RichText::new(format!(
                "Uses the current tab, filters and search in the main window. Makes {count} image{}.",
                if count == 1 { "" } else { "s" }
            ))
            .size(12.5)
            .color(MUTED),
        );
        ui.separator();

        if list.is_empty() {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("Nothing to export with these filters.").color(MUTED));
            });
            return;
        }
        let Some(job) = self.export_job.as_mut() else {
            ui.label(RichText::new("Preparing the preview…").color(MUTED));
            return;
        };
        let status = job.status.clone();
        let guard = status.lock().unwrap();
        let busy = !matches!(&*guard, JobStatus::Ready(_));
        let progress = match &*guard {
            JobStatus::Downloading => {
                let done = job.progress.load(Ordering::Relaxed);
                Some((
                    done as f32 / job.total.max(1) as f32,
                    format!("Getting icons {done} of {}", job.total),
                ))
            }
            JobStatus::Composing { page, pages } => Some((
                job.progress.load(Ordering::Relaxed) as f32 / job.total.max(1) as f32,
                format!("Drawing image {page} of {pages}"),
            )),
            JobStatus::Failed(e) => {
                ui.label(
                    RichText::new(format!("Couldn't build the images: {e}"))
                        .color(Color32::from_rgb(240, 110, 110)),
                );
                return;
            }
            JobStatus::Ready(_) => None,
        };
        if busy {
            ui.ctx().request_repaint();
        }

        // Show the finished pages, or the previous preview (dimmed) while a
        // new one is being drawn.
        let (textures, sizes) = if !job.textures.is_empty() {
            (&job.textures, &job.sizes)
        } else if let Some((t, s, _)) = &job.prev {
            (t, s)
        } else {
            (&job.textures, &job.sizes)
        };
        if textures.is_empty() {
            if let Some((frac, text)) = &progress {
                ui.add_space(20.0);
                ui.add(egui::ProgressBar::new(*frac).text(text.as_str()));
                ui.label(RichText::new("Icons are cached, so the next preview is faster.").color(MUTED));
            }
            return;
        }

        // --- page navigation + zoom controls
        #[derive(Clone, Copy)]
        enum ZoomReq {
            In,
            Out,
            Fit,
            Actual,
        }
        let n = textures.len();
        let old_page = job.page.min(n - 1);
        let mut page = old_page;
        let mut zoom_req: Option<ZoomReq> = None;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(page > 0, egui::Button::new(format!("{I_PREV}  Previous")))
                .clicked()
            {
                page -= 1;
            }
            ui.label(
                RichText::new(format!("Image {} of {n}", page + 1))
                    .strong()
                    .color(Color32::WHITE),
            );
            if ui
                .add_enabled(page + 1 < n, egui::Button::new(format!("Next  {I_NEXT}")))
                .clicked()
            {
                page += 1;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(14.0);
                let [w, h] = sizes[page.min(sizes.len() - 1)];
                ui.label(RichText::new(format!("{w} × {h} px")).color(MUTED));
                ui.separator();
                if ui.button(I_ZOOM_IN).on_hover_text("Zoom in").clicked() {
                    zoom_req = Some(ZoomReq::In);
                }
                ui.label(
                    RichText::new(format!("{:.0}%", job.zoom_pct))
                        .monospace()
                        .color(TEXT),
                );
                if ui.button(I_ZOOM_OUT).on_hover_text("Zoom out").clicked() {
                    zoom_req = Some(ZoomReq::Out);
                }
                if ui.button("1:1").on_hover_text("Actual size").clicked() {
                    zoom_req = Some(ZoomReq::Actual);
                }
                if ui
                    .button(format!("{I_FIT} Fit"))
                    .on_hover_text("Fit the whole image (double-click the image)")
                    .clicked()
                {
                    zoom_req = Some(ZoomReq::Fit);
                }
                if let Some((_, text)) = &progress {
                    ui.separator();
                    ui.add(egui::Spinner::new().size(14.0));
                    ui.label(RichText::new(text).color(MUTED));
                }
            });
        });
        if page != old_page {
            job.zoom = 1.0;
            job.pan = Vec2::ZERO;
        }
        ui.add_space(6.0);

        // --- the image: fits by default; scroll zooms toward the cursor,
        // drag pans, double-click fits again.
        let tex = &textures[page];
        let real_w = sizes[page.min(sizes.len() - 1)][0] as f32;
        let avail = ui.available_size() - vec2(0.0, 52.0);
        let view = vec2(avail.x, avail.y.max(60.0));
        let (rect, resp) = ui.allocate_exact_size(view, Sense::click_and_drag());
        let tsize = tex.size_vec2();
        let fit = (view.x / tsize.x).min(view.y / tsize.y).min(1.0);
        let actual = (real_w / (tsize.x * fit)).max(1.0); // zoom where 1 px = 1 px
        let max_zoom = (actual * 4.0).max(8.0);
        let (mut zoom, mut pan) = (job.zoom.clamp(1.0, max_zoom), job.pan);
        let zoom_about = |zoom: &mut f32, pan: &mut Vec2, new_zoom: f32, anchor: egui::Pos2| {
            let rel = anchor - (rect.center() + *pan);
            *pan = (anchor - rel * (new_zoom / *zoom)) - rect.center();
            *zoom = new_zoom;
        };
        let target = match zoom_req {
            Some(ZoomReq::In) => Some((zoom * 1.25).min(max_zoom)),
            Some(ZoomReq::Out) => Some((zoom / 1.25).max(1.0)),
            Some(ZoomReq::Actual) => Some(actual.min(max_zoom)),
            Some(ZoomReq::Fit) => {
                (zoom, pan) = (1.0, Vec2::ZERO);
                None
            }
            None => None,
        };
        if let Some(t) = target {
            zoom_about(&mut zoom, &mut pan, t, rect.center());
        }
        if resp.hovered() {
            let (scroll, pinch, pointer) =
                ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta(), i.pointer.hover_pos()));
            let factor = pinch * (scroll * 0.0018).exp();
            if (factor - 1.0).abs() > 1e-4 {
                if let Some(p) = pointer {
                    let nz = (zoom * factor).clamp(1.0, max_zoom);
                    zoom_about(&mut zoom, &mut pan, nz, p);
                }
            }
        }
        if resp.dragged() {
            pan += resp.drag_delta();
        }
        if resp.double_clicked() {
            (zoom, pan) = (1.0, Vec2::ZERO);
        }
        let disp = tsize * fit * zoom;
        let max_pan = ((disp - view) * 0.5).max(Vec2::ZERO);
        pan = pan.clamp(-max_pan, max_pan);
        if zoom > 1.001 {
            if resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            } else if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
        }
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, Rounding::same(6.0), Color32::from_rgb(14, 15, 19));
        painter.image(
            tex.id(),
            Rect::from_center_size(rect.center() + pan, disp),
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            if busy { Color32::from_gray(110) } else { Color32::WHITE },
        );
        job.zoom = zoom;
        job.pan = pan;
        job.zoom_pct = disp.x / real_w.max(1.0) * 100.0;
        ui.add_space(8.0);

        // --- save: hovering "Save N images" reveals "Save current"
        let mut save_all = false;
        let mut save_current = false;
        ui.horizontal(|ui| {
            let label = if n == 1 {
                format!("{I_SAVE}  Save image")
            } else {
                format!("{I_SAVE}  Save {n} images")
            };
            let save = ui.add_enabled(
                !busy,
                egui::Button::new(RichText::new(label).strong().color(ON_ACCENT))
                    .fill(ACCENT)
                    .min_size(vec2(150.0, 34.0)),
            );
            save_all = save.clicked();
            let mut zone = save.rect;
            if n > 1 {
                let t = ui.ctx().animate_bool_with_time(
                    egui::Id::new("save_current_reveal"),
                    job.save_hover && !busy,
                    0.16,
                );
                if t > 0.01 {
                    let r = ui
                        .scope(|ui| {
                            ui.set_opacity(t);
                            ui.add(
                                egui::Button::new(
                                    RichText::new(format!("{I_IMAGE}  Save current")).color(TEXT),
                                )
                                .fill(CARD)
                                .stroke(Stroke::new(1.0_f32, BORDER))
                                .min_size(vec2(0.0, 34.0)),
                            )
                        })
                        .inner;
                    zone = zone.union(r.rect);
                    if t > 0.5 {
                        save_current = r
                            .on_hover_text(format!("Save only image {}", page + 1))
                            .clicked();
                    }
                }
            }
            job.save_hover = ui.rect_contains_pointer(zone.expand(6.0));
            match &job.saved {
                Some(Ok((dir, files))) => {
                    ui.label(
                        RichText::new(format!(
                            "Saved {files} image{}",
                            if *files == 1 { "" } else { "s" }
                        ))
                        .color(Color32::from_rgb(120, 210, 130)),
                    );
                    if ui.link(format!("{I_FOLDER} Open folder")).clicked() {
                        open_folder(dir);
                    }
                }
                Some(Err(e)) => {
                    ui.label(RichText::new(e).color(Color32::from_rgb(240, 110, 110)));
                }
                None => {}
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(14.0);
                ui.label(
                    RichText::new("Scroll to zoom · drag to move · double-click to fit")
                        .size(12.0)
                        .color(MUTED),
                );
            });
        });
        if save_all || save_current {
            if let JobStatus::Ready(pages) = &*guard {
                let pick: Vec<(usize, &[u8])> = if save_current {
                    vec![(page + 1, pages[page].png.as_slice())]
                } else {
                    pages.iter().enumerate().map(|(i, p)| (i + 1, p.png.as_slice())).collect()
                };
                job.saved = Some(save_pages(&pick, pages.len(), &job.title));
            }
        }
        job.page = page;
    }
}

// ---------------------------------------------------------------------------
// App loop
// ---------------------------------------------------------------------------

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_shot(ctx);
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

        sweep_icons(ctx);
        title_bar(ctx, l, ix);
        resize_grip(ctx, "main");
        st.rail(ctx);

        if st.view == View::Overview {
            egui::CentralPanel::default()
                .frame(egui::Frame::none().fill(BG).inner_margin(Margin::symmetric(28.0, 8.0)))
                .show(ctx, |ui| st.overview(ui, l, ix));
            return;
        }

        let list = filtered(l, &st.f, st.sort);
        st.status_bar(ctx, list.len(), ix);
        st.details(ctx, l);
        st.export_ui(ctx, l, ix, &list);
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG).inner_margin(Margin {
                left: 16.0,
                right: 16.0,
                top: 4.0,
                bottom: 8.0,
            }))
            .show(ctx, |ui| match st.view {
                View::Locker => st.locker_view(ui, l, ix, &list),
                View::List => st.list_view(ui, l, ix, &list),
                View::Overview => {}
            });
    }
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if let Some(code) = cli_export(&args) {
        std::process::exit(code);
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([820.0, 500.0])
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
