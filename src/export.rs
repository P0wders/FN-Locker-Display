//! Locker images: render the shown cosmetics as PNG pages, and the export
//! window (options on the left, a live preview on the right).

use crate::data::*;
use crate::theme::*;
use crate::widgets::*;
use eframe::egui::{self, pos2, vec2, Color32, Margin, Rect, Rounding, Sense, Stroke, Vec2};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

pub const TILE: u32 = 128;
const HEADER_H: u32 = 76;
const FOOTER_H: u32 = 36;

/// How each cosmetic is drawn in the export (named after FModel's icon styles).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default, Debug)]
pub enum IconStyle {
    #[default]
    Default,
    Flat,
    Cataba,
    NoBackground,
}

impl IconStyle {
    pub const ALL: [IconStyle; 4] = [IconStyle::Default, IconStyle::Flat, IconStyle::Cataba, IconStyle::NoBackground];
    pub fn label(self) -> &'static str {
        match self {
            IconStyle::Default => "Default",
            IconStyle::Flat => "Flat",
            IconStyle::Cataba => "Cataba",
            IconStyle::NoBackground => "No Background",
        }
    }
    pub fn from_arg(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "default" => Some(IconStyle::Default),
            "flat" => Some(IconStyle::Flat),
            "cataba" => Some(IconStyle::Cataba),
            "none" | "nobackground" | "no-background" => Some(IconStyle::NoBackground),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Hash)]
pub struct RenderOpts {
    pub style: IconStyle,
    pub names: bool,
    pub footer: bool,
    pub transparent: bool,
}

#[derive(Clone)]
pub struct ExportItem {
    pub template_id: String,
    pub name: String,
    pub rarity: String,
    pub url: Option<String>,
}

/// An export in progress, shared between the render threads and the UI.
#[derive(Default)]
pub struct JobState {
    /// One slot per image, filled as each one finishes (in any order), so
    /// the preview can show image 1 while the rest are still being drawn.
    pub pages: Vec<Option<RenderedPage>>,
    pub failed: Option<String>,
}

impl JobState {
    pub fn done(&self) -> usize {
        self.pages.iter().filter(|p| p.is_some()).count()
    }
    pub fn complete(&self) -> bool {
        !self.pages.is_empty() && self.pages.iter().all(Option::is_some)
    }
}

/// A finished export image, kept compressed (about 1 MB instead of about
/// 7 MB of raw pixels). `preview` is the pixels for the on-screen preview; it's
/// handed to the GPU once and then dropped.
pub struct RenderedPage {
    pub png: Vec<u8>,
    pub size: [u32; 2],
    preview: Option<egui::ColorImage>,
}

#[derive(Clone, Copy, PartialEq)]
pub struct ExportParams {
    pub per_image: usize,
    pub by_rarity: bool,
    pub opts: RenderOpts,
    pub list_sig: u64,
}

pub struct ExportJob {
    params: ExportParams,
    cancel: Arc<AtomicBool>,
    /// Icons fetched so far.
    progress: Arc<AtomicUsize>,
    total: usize,
    status: Arc<Mutex<JobState>>,
    title: String,
    /// One per image; `None` until that image is drawn.
    textures: Vec<Option<egui::TextureHandle>>,
    sizes: Vec<[u32; 2]>,
    page: usize,
    /// The previous preview: an image not redrawn yet is shown dimmed from it.
    prev: Option<PrevPreview>,
    saved: Option<Result<(PathBuf, usize), String>>,
    /// Preview zoom (1 = fit), pan offset, and the shown zoom in % of real pixels.
    zoom: f32,
    pan: Vec2,
    zoom_pct: f32,
}

type PrevPreview = (Vec<Option<egui::TextureHandle>>, Vec<[u32; 2]>, usize);

pub fn list_sig(list: &[usize]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    list.hash(&mut h);
    h.finish()
}

pub fn category_title(typ: Option<&str>, favorites: bool) -> String {
    match (typ, favorites) {
        (Some(k), true) => format!("Favorite {}", type_plural(k)),
        (Some(k), false) => type_plural(k).to_string(),
        (None, true) => "Favorites".to_string(),
        (None, false) => "All cosmetics".to_string(),
    }
}

pub fn export_items(l: &Locker, list: &[usize], by_rarity: bool) -> Vec<ExportItem> {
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

pub fn slug(s: &str) -> String {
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

/// Parallel icon downloads during an export.
const FETCH_WORKERS: usize = 16;

/// One HTTP client for every download, so connections are kept open and
/// reused. (`ureq::get` builds a new client per call: every icon then paid a
/// fresh TCP + TLS handshake, ~100 ms, against ~20 ms for the icon itself.)
fn http() -> &'static ureq::Agent {
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .max_idle_connections_per_host(FETCH_WORKERS * 2)
            .timeout(std::time::Duration::from_secs(20))
            .build()
    })
}

/// Bytes of a URL, cached on disk under `cache`.
fn fetch_cached(url: &str, cache: &Path) -> Option<Vec<u8>> {
    if let Ok(b) = std::fs::read(cache) {
        return Some(b);
    }
    let resp = http().get(url).call().ok()?;
    let mut b = Vec::new();
    std::io::Read::read_to_end(&mut resp.into_reader(), &mut b).ok()?;
    if let Some(dir) = cache.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(cache, &b);
    Some(b)
}

/// Icon for one item: disk cache first (cache/icons), then download.
fn fetch_icon(item: &ExportItem) -> Option<image::RgbaImage> {
    let cache = Path::new("cache/icons").join(format!("{}.png", slug(&item.template_id)));
    let bytes = fetch_cached(item.url.as_ref()?, &cache)?;
    let img = image::load_from_memory(&bytes).ok()?;
    Some(img.resize(TILE, TILE, image::imageops::FilterType::Triangle).to_rgba8())
}

/// Full-size image (icon.png) for the Home banner and "Save icon".
pub fn fetch_big(template_id: &str, url: &str) -> Option<image::DynamicImage> {
    let cache = Path::new("cache/big").join(format!("{}.png", slug(template_id)));
    image::load_from_memory(&fetch_cached(url, &cache)?).ok()
}

// ---------------------------------------------------------------------------
// Drawing into an RgbaImage
// ---------------------------------------------------------------------------

struct Fonts {
    display: ab_glyph::FontArc,
    body: ab_glyph::FontArc,
}

fn fonts() -> Fonts {
    Fonts {
        display: ab_glyph::FontArc::try_from_slice(include_bytes!("../assets/Anton-Regular.ttf")).expect("Anton font"),
        body: ab_glyph::FontArc::try_from_slice(include_bytes!("../assets/Inter-SemiBold.otf")).expect("Inter font"),
    }
}

/// Source-over blend of colour `c` with opacity `a` onto pixel (x, y).
fn over(img: &mut image::RgbaImage, x: i32, y: i32, c: [u8; 3], a: f32) {
    if x < 0 || y < 0 || x >= img.width() as i32 || y >= img.height() as i32 {
        return;
    }
    let a = a.clamp(0.0, 1.0);
    if a <= 0.0 {
        return;
    }
    let p = img.get_pixel_mut(x as u32, y as u32);
    let da = p.0[3] as f32 / 255.0;
    let oa = a + da * (1.0 - a);
    for k in 0..3 {
        p.0[k] = ((c[k] as f32 * a + p.0[k] as f32 * da * (1.0 - a)) / oa.max(1e-6)).round() as u8;
    }
    p.0[3] = (oa * 255.0).round() as u8;
}

fn fill_rect(img: &mut image::RgbaImage, x: u32, y: u32, w: u32, h: u32, c: [u8; 3], a: f32) {
    for yy in y..y + h {
        for xx in x..x + w {
            over(img, xx as i32, yy as i32, c, a);
        }
    }
}

fn text_w(f: &ab_glyph::FontArc, s: &str, px: f32) -> f32 {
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

fn line_h(f: &ab_glyph::FontArc, px: f32) -> f32 {
    use ab_glyph::{Font, ScaleFont};
    let sf = f.as_scaled(ab_glyph::PxScale::from(px));
    sf.ascent() - sf.descent()
}

/// Draw text with its line box starting at `top`.
#[allow(clippy::too_many_arguments)]
fn draw_text(img: &mut image::RgbaImage, f: &ab_glyph::FontArc, s: &str, x: f32, top: f32, px: f32, c: [u8; 3], alpha: f32) {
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
                over(img, b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32, c, cov * alpha);
            });
        }
    }
}

/// Text with a soft 1 px drop shadow (readable on any background).
#[allow(clippy::too_many_arguments)]
fn draw_text_shadow(img: &mut image::RgbaImage, f: &ab_glyph::FontArc, s: &str, x: f32, top: f32, px: f32, c: [u8; 3]) {
    draw_text(img, f, s, x + 1.0, top + 1.5, px, [0, 0, 0], 0.45);
    draw_text(img, f, s, x, top, px, c, 1.0);
}

/// Shrink (then, if needed, truncate) a name so it fits `max_w`.
fn fit_name(f: &ab_glyph::FontArc, name: &str, max_w: f32, start: f32) -> (String, f32) {
    let mut px = start;
    while px > start * 0.62 && text_w(f, name, px) > max_w {
        px -= 0.5;
    }
    if text_w(f, name, px) > max_w {
        let mut chars: Vec<char> = name.chars().collect();
        while chars.len() > 2 {
            chars.pop();
            let t: String = chars.iter().collect::<String>().trim_end().to_string() + "…";
            if text_w(f, &t, px) <= max_w {
                return (t, px);
            }
        }
    }
    (name.to_string(), px)
}

/// One cosmetic tile at (x, y), TILE × TILE, in the chosen style.
fn draw_tile_px(
    img: &mut image::RgbaImage,
    x: u32,
    y: u32,
    it: &ExportItem,
    icon: Option<&image::RgbaImage>,
    opts: &RenderOpts,
    f: &Fonts,
) {
    let t = TILE;
    let c = rarity_color(&it.rarity);
    let tf = t as f32;
    match opts.style {
        IconStyle::Default => match crate::rarity_art::card(&it.rarity, t, t) {
            // fortnite.gg-style card: the rarity image with their vignette.
            Some(bg) => {
                for (xx, yy, px) in bg.enumerate_pixels() {
                    img.put_pixel(x + xx, y + yy, image::Rgba([px[0], px[1], px[2], 255]));
                }
            }
            None => {
                for yy in 0..t {
                    for xx in 0..t {
                        let px = rarity_gradient_px(c, (xx as f32 + 0.5) / tf, (yy as f32 + 0.5) / tf);
                        img.put_pixel(x + xx, y + yy, image::Rgba([px[0], px[1], px[2], 255]));
                    }
                }
            }
        },
        IconStyle::Flat => {
            let light = lerp_c(c, Color32::WHITE, 0.28);
            for yy in 0..t {
                for xx in 0..t {
                    let (u, v) = (xx as f32 / tf, yy as f32 / tf);
                    let col = if v > 0.56 + (0.5 - u) * 0.36 { light } else { c };
                    img.put_pixel(x + xx, y + yy, image::Rgba([col.r(), col.g(), col.b(), 255]));
                }
            }
        }
        IconStyle::Cataba => {
            for yy in 0..t {
                let col = lerp_c(lerp_c(c, Color32::WHITE, 0.08), shade(c, 0.5), yy as f32 / tf);
                for xx in 0..t {
                    img.put_pixel(x + xx, y + yy, image::Rgba([col.r(), col.g(), col.b(), 255]));
                }
            }
        }
        IconStyle::NoBackground => {}
    }
    if let Some(icon) = icon {
        let ox = x + (t - icon.width()) / 2;
        let oy = y + (t - icon.height()) / 2;
        image::imageops::overlay(img, icon, ox as i64, oy as i64);
    }
    if !opts.names {
        return;
    }
    let band = (tf * 0.22) as u32;
    let pad = 6.0;
    match opts.style {
        IconStyle::Default => {
            fill_rect(img, x, y + t - band, t, band, [0, 0, 0], 0.32);
            let (name, px) = fit_name(&f.display, &it.name, tf - 2.0 * pad, 17.0);
            let tw = text_w(&f.display, &name, px);
            let ty = (y + t - band) as f32 + (band as f32 - line_h(&f.display, px)) / 2.0;
            draw_text_shadow(img, &f.display, &name, x as f32 + (tf - tw) / 2.0, ty, px, [255, 255, 255]);
        }
        IconStyle::Flat => {
            let (name, px) = fit_name(&f.display, &it.name, tf - 2.0 * pad, 17.0);
            let tw = text_w(&f.display, &name, px);
            let ty = (y + t) as f32 - line_h(&f.display, px) - 4.0;
            draw_text_shadow(img, &f.display, &name, (x + t) as f32 - tw - pad, ty, px, [255, 255, 255]);
        }
        IconStyle::Cataba => {
            fill_rect(img, x, y + t - band, t, band, [0, 0, 0], 0.66);
            let lc = lerp_c(c, Color32::WHITE, 0.2);
            fill_rect(img, x, y + t - band, t, 3, [lc.r(), lc.g(), lc.b()], 1.0);
            let (name, px) = fit_name(&f.display, &it.name.to_uppercase(), tf - 2.0 * pad, 16.0);
            let tw = text_w(&f.display, &name, px);
            let ty = (y + t - band) as f32 + 1.5 + (band as f32 - line_h(&f.display, px)) / 2.0;
            draw_text(img, &f.display, &name, x as f32 + (tf - tw) / 2.0, ty, px, [255, 255, 255], 1.0);
        }
        IconStyle::NoBackground => {
            let (name, px) = fit_name(&f.display, &it.name, tf - 2.0 * pad, 16.0);
            let tw = text_w(&f.display, &name, px);
            let ty = (y + t) as f32 - line_h(&f.display, px) - 3.0;
            draw_text(img, &f.display, &name, x as f32 + (tf - tw) / 2.0 + 1.0, ty + 1.5, px, [0, 0, 0], 0.7);
            draw_text(img, &f.display, &name, x as f32 + (tf - tw) / 2.0, ty, px, [255, 255, 255], 1.0);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn compose_page(
    items: &[ExportItem],
    icons: &[Option<image::RgbaImage>],
    f: &Fonts,
    opts: &RenderOpts,
    accent_rgb: [u8; 3],
    title: &str,
    owner: &str,
    total: usize,
    page: usize,
    pages: usize,
    when: &str,
) -> image::RgbaImage {
    let n = items.len() as u32;
    let cols = ((n as f32).sqrt().ceil() as u32).clamp(6, 24);
    let rows = n.div_ceil(cols).max(1);
    let gap = 4u32;
    let footer_h = if opts.footer { FOOTER_H } else { 0 };
    let grid_w = cols * TILE + (cols - 1) * gap;
    let w = grid_w + 2 * gap * 2;
    let h = HEADER_H + rows * TILE + (rows - 1) * gap + gap * 2 + footer_h;
    let bg = if opts.transparent { [0, 0, 0, 0] } else { [16, 17, 20, 255] };
    let mut img = image::RgbaImage::from_pixel(w, h, image::Rgba(bg));

    // Header: accent fading into the background, owner's name on the left,
    // category, count and page on the right.
    if !opts.transparent {
        let ac = Color32::from_rgb(accent_rgb[0], accent_rgb[1], accent_rgb[2]);
        let from = lerp_c(shade(ac, 0.32), Color32::from_rgb(16, 17, 20), 0.15);
        for xx in 0..w {
            let col = lerp_c(from, Color32::from_rgb(16, 17, 20), (xx as f32 / w as f32 * 1.4).min(1.0));
            for yy in 0..HEADER_H - 6 {
                img.put_pixel(xx, yy, image::Rgba([col.r(), col.g(), col.b(), 255]));
            }
        }
    }
    let lav = {
        let ac = Color32::from_rgb(accent_rgb[0], accent_rgb[1], accent_rgb[2]);
        let c = lerp_c(ac, Color32::WHITE, 0.55);
        [c.r(), c.g(), c.b()]
    };
    let head = if owner.is_empty() { "MY LOCKER".to_string() } else { format!("{}'S LOCKER", owner.to_uppercase()) };
    let hy = (HEADER_H as f32 - 6.0 - line_h(&f.display, 40.0)) / 2.0;
    draw_text(&mut img, &f.display, &head, 20.0, hy, 40.0, [255, 255, 255], 1.0);
    let mut right = format!("{} · {} ITEMS", title.to_uppercase(), thousands(total));
    if pages > 1 {
        right.push_str(&format!(" · {page} / {pages}"));
    }
    let rw = text_w(&f.display, &right, 22.0);
    let ry = (HEADER_H as f32 - 6.0 - line_h(&f.display, 22.0)) / 2.0;
    draw_text(&mut img, &f.display, &right, w as f32 - rw - 20.0, ry, 22.0, lav, 1.0);

    let gx0 = gap * 2;
    let gy0 = HEADER_H + gap;
    for (i, it) in items.iter().enumerate() {
        let (cx, cy) = (i as u32 % cols, i as u32 / cols);
        let (x, y) = (gx0 + cx * (TILE + gap), gy0 + cy * (TILE + gap));
        draw_tile_px(&mut img, x, y, it, icons.get(i).and_then(|o| o.as_ref()), opts, f);
    }

    if opts.footer {
        let fy = (h - FOOTER_H) as f32 + (FOOTER_H as f32 - line_h(&f.body, 15.0)) / 2.0;
        draw_text(&mut img, &f.body, when, 18.0, fy, 15.0, [215, 216, 222], 1.0);
        let brand = "FN Locker Display";
        let tw = text_w(&f.body, brand, 14.0);
        draw_text(&mut img, &f.body, brand, w as f32 - tw - 18.0, fy + 1.0, 14.0, [128, 130, 140], 1.0);
    }
    img
}

/// (year, month, day, hour, minute, second) in UTC.
pub fn utc_now() -> (i64, u32, u32, u32, u32, u32) {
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

/// Icons of one export, fetched ahead of the images being drawn.
struct IconSlots {
    /// `None` until fetched; then `Some(icon)` (`icon` is `None` if it failed).
    icons: Vec<Option<Option<image::RgbaImage>>>,
    finished: Vec<bool>,
    /// Lowest image not finished yet. Fetching stays a few images ahead of
    /// it, so memory holds a few images' worth of icons, not the whole export.
    floor: usize,
}

/// Build the export images.
///
/// A pipeline instead of one image at a time:
/// - `FETCH_WORKERS` threads download (one shared HTTP client, so
///   connections are reused) and decode the icons, in image order, staying a
///   few images ahead of the drawing;
/// - up to 3 threads draw and PNG-compress images in parallel as soon as
///   their icons are in, and publish each one to `state` straight away.
///
/// Peak memory stays around a few images' worth (icons + pixels).
#[allow(clippy::too_many_arguments)]
fn render_pages(
    items: Vec<ExportItem>,
    per_image: usize,
    opts: RenderOpts,
    accent_rgb: [u8; 3],
    title: &str,
    owner: &str,
    progress: &Arc<AtomicUsize>,
    state: &Arc<Mutex<JobState>>,
    cancel: &Arc<AtomicBool>,
    with_preview: bool,
) -> Result<(), String> {
    use image::ImageEncoder;
    use std::sync::Condvar;
    use std::time::Duration;

    let n = items.len();
    if n == 0 {
        return Err("Nothing to export.".into());
    }
    let per = per_image.max(1);
    let pages = n.div_ceil(per);
    state.lock().unwrap().pages = (0..pages).map(|_| None).collect();
    // 3 is the sweet spot measured on a 2,359-item locker: 1 → 1.57 s, 2 → 0.83 s,
    // 3 → 0.61 s, 4 → 0.53 s, each extra one costing ~15-25 MB while drawing.
    let drawers = std::thread::available_parallelism().map_or(2, |c| c.get() / 2).clamp(1, 3).min(pages);
    let lookahead = drawers + 2;
    let (y, mo, d, hh, mi, _) = utc_now();
    let when = format!("{d} {} {y} · {hh:02}:{mi:02} UTC", MONTHS[(mo - 1) as usize]);

    let slots = Mutex::new(IconSlots {
        icons: (0..n).map(|_| None).collect(),
        finished: vec![false; pages],
        floor: 0,
    });
    let changed = Condvar::new();
    let next_item = AtomicUsize::new(0);
    let next_page = AtomicUsize::new(0);
    let error: Mutex<Option<String>> = Mutex::new(None);
    // Waits re-check `cancel` this often.
    let tick = Duration::from_millis(50);

    std::thread::scope(|s| {
        for _ in 0..FETCH_WORKERS.min(n) {
            s.spawn(|| loop {
                let i = next_item.fetch_add(1, Ordering::Relaxed);
                if i >= n {
                    break;
                }
                {
                    let mut g = slots.lock().unwrap();
                    while i / per >= g.floor + lookahead && !cancel.load(Ordering::Relaxed) {
                        g = changed.wait_timeout(g, tick).unwrap().0;
                    }
                }
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let icon = fetch_icon(&items[i]);
                progress.fetch_add(1, Ordering::Relaxed);
                slots.lock().unwrap().icons[i] = Some(icon);
                changed.notify_all();
            });
        }
        for _ in 0..drawers {
            s.spawn(|| {
                let f = fonts();
                loop {
                    let p = next_page.fetch_add(1, Ordering::Relaxed);
                    if p >= pages || cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    let (a, b) = (p * per, ((p + 1) * per).min(n));
                    let icons: Vec<Option<image::RgbaImage>> = {
                        let mut g = slots.lock().unwrap();
                        while !g.icons[a..b].iter().all(Option::is_some) {
                            if cancel.load(Ordering::Relaxed) {
                                return;
                            }
                            g = changed.wait_timeout(g, tick).unwrap().0;
                        }
                        g.icons[a..b].iter_mut().map(|s| s.take().flatten()).collect()
                    };
                    let img = compose_page(&items[a..b], &icons, &f, &opts, accent_rgb, title, owner, n, p + 1, pages, &when);
                    drop(icons);
                    let (w, h) = (img.width(), img.height());
                    let mut png = Vec::new();
                    let encoded = image::codecs::png::PngEncoder::new_with_quality(
                        &mut png,
                        image::codecs::png::CompressionType::Fast,
                        image::codecs::png::FilterType::Adaptive,
                    )
                    .write_image(img.as_raw(), w, h, image::ExtendedColorType::Rgba8);
                    if let Err(e) = encoded {
                        *error.lock().unwrap() = Some(format!("Couldn't encode image {}: {e}", p + 1));
                        cancel.store(true, Ordering::Relaxed);
                        break;
                    }
                    let preview = with_preview.then(|| preview_image(&img));
                    drop(img);
                    state.lock().unwrap().pages[p] = Some(RenderedPage { png, size: [w, h], preview });
                    let mut g = slots.lock().unwrap();
                    g.finished[p] = true;
                    while g.floor < pages && g.finished[g.floor] {
                        g.floor += 1;
                    }
                    drop(g);
                    changed.notify_all();
                }
            });
        }
    });

    if let Some(e) = error.into_inner().unwrap() {
        return Err(e);
    }
    if cancel.load(Ordering::Relaxed) {
        return Err("Cancelled".into());
    }
    Ok(())
}

/// Write the given (page number, PNG data) pairs to exports/<category>-<timestamp>/.
/// Files are numbered by page when the export has more than one image.
pub fn save_pages(pages: &[(usize, &[u8])], total: usize, title: &str) -> Result<(PathBuf, usize), String> {
    let (y, mo, d, hh, mi, ss) = utc_now();
    let name = slug(title);
    let dir = std::env::current_dir()
        .unwrap_or_default()
        .join("exports")
        .join(format!("{name}-{y:04}-{mo:02}-{d:02}_{hh:02}{mi:02}{ss:02}"));
    std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't create {}: {e}", dir.display()))?;
    for (num, png) in pages {
        let file = if total > 1 { dir.join(format!("{name}-{num}.png")) } else { dir.join(format!("{name}.png")) };
        std::fs::write(&file, png).map_err(|e| format!("Couldn't save {}: {e}", file.display()))?;
    }
    Ok((dir, pages.len()))
}

pub fn open_folder(dir: &Path) {
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer").arg(dir).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(dir).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
}

/// Save one item's full-size icon to exports/icons/ (in the background).
pub fn save_icon_async(template_id: String, name: String, url: String, out: Arc<Mutex<Option<Result<PathBuf, String>>>>) {
    *out.lock().unwrap() = None;
    std::thread::spawn(move || {
        let res = (|| {
            let img = fetch_big(&template_id, &url).ok_or_else(|| format!("Couldn't download the icon for {name}"))?;
            let dir = std::env::current_dir().unwrap_or_default().join("exports").join("icons");
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let file = dir.join(format!("{}.png", slug(&name)));
            img.save(&file).map_err(|e| e.to_string())?;
            Ok(file)
        })();
        *out.lock().unwrap() = Some(res);
    });
}

fn start_export(items: Vec<ExportItem>, params: ExportParams, accent_rgb: [u8; 3], title: String, owner: String) -> ExportJob {
    let progress = Arc::new(AtomicUsize::new(0));
    let status = Arc::new(Mutex::new(JobState::default()));
    let cancel = Arc::new(AtomicBool::new(false));
    let total = items.len();
    let pages = total.div_ceil(params.per_image.max(1)).max(1);
    let (p2, s2, c2, t2) = (progress.clone(), status.clone(), cancel.clone(), title.clone());
    std::thread::spawn(move || {
        if let Err(e) = render_pages(items, params.per_image, params.opts, accent_rgb, &t2, &owner, &p2, &s2, &c2, true) {
            if !c2.load(Ordering::Relaxed) || e != "Cancelled" {
                s2.lock().unwrap().failed = Some(e);
            }
        }
    });
    ExportJob {
        params,
        cancel,
        progress,
        total,
        status,
        title,
        textures: vec![None; pages],
        sizes: vec![[0, 0]; pages],
        page: 0,
        prev: None,
        saved: None,
        zoom: 1.0,
        pan: Vec2::ZERO,
        zoom_pct: 100.0,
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
    color_image([src.width() as usize, src.height() as usize], src.as_raw())
}

/// Headless export:
/// `FNLockerDisplay --export <type|all> [--per N] [--json path] [--style default|flat|cataba|none]
///  [--no-names] [--no-footer] [--transparent]`.
pub fn cli_export(args: &[String]) -> Option<i32> {
    let pos = args.iter().position(|a| a == "--export")?;
    let opt = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let flag = |k: &str| args.iter().any(|a| a == k);
    let typ = args.get(pos + 1).filter(|a| !a.starts_with("--")).cloned().unwrap_or_else(|| "all".into());
    let per = opt("--per").and_then(|s| s.parse().ok()).unwrap_or(100);
    let json = opt("--json").unwrap_or_else(|| "cosmetics.json".into());
    let style = match opt("--style") {
        Some(s) => match IconStyle::from_arg(&s) {
            Some(st) => st,
            None => {
                eprintln!("Unknown --style {s} (use default, flat, cataba or none)");
                return Some(2);
            }
        },
        None => IconStyle::Default,
    };
    let l = match load_locker(&json) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("{e}");
            return Some(1);
        }
    };
    let f = Filters { typ: (typ != "all").then_some(typ), ..Default::default() };
    let list = filtered(&l, &f, Sort::Type, false, &Default::default());
    let title = category_title(f.typ.as_deref(), false);
    let items = export_items(&l, &list, true);
    let opts = RenderOpts {
        style,
        names: !flag("--no-names"),
        footer: !flag("--no-footer"),
        transparent: flag("--transparent"),
    };
    let accent_rgb = Settings::load().accent;
    let progress = Arc::new(AtomicUsize::new(0));
    let status = Arc::new(Mutex::new(JobState::default()));
    let cancel = Arc::new(AtomicBool::new(false));
    let res = render_pages(items, per, opts, accent_rgb, &title, &l.display_name, &progress, &status, &cancel, false)
        .and_then(|()| {
            let st = status.lock().unwrap();
            let all: Vec<(usize, &[u8])> =
                st.pages.iter().flatten().enumerate().map(|(i, p)| (i + 1, p.png.as_slice())).collect();
            save_pages(&all, st.pages.len(), &title)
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

// ---------------------------------------------------------------------------
// Style previews: the four styles rendered with a real item, by the same code
// that draws the export.
// ---------------------------------------------------------------------------

pub struct StylePreviews {
    key: Option<(String, bool)>,
    pending: Arc<Mutex<Option<Vec<egui::ColorImage>>>>,
    textures: Vec<egui::TextureHandle>,
}

impl Default for StylePreviews {
    fn default() -> Self {
        Self { key: None, pending: Arc::new(Mutex::new(None)), textures: Vec::new() }
    }
}

impl StylePreviews {
    fn update(&mut self, ctx: &egui::Context, sample: Option<ExportItem>, names: bool) {
        let Some(sample) = sample else { return };
        let key = (sample.template_id.clone(), names);
        if self.key.as_ref() != Some(&key) {
            self.key = Some(key);
            let out = self.pending.clone();
            let ctx2 = ctx.clone();
            std::thread::spawn(move || {
                let icon = fetch_icon(&sample);
                let f = fonts();
                let imgs = IconStyle::ALL
                    .iter()
                    .map(|&style| {
                        let mut img = image::RgbaImage::from_pixel(TILE, TILE, image::Rgba([0, 0, 0, 0]));
                        let opts = RenderOpts { style, names, footer: false, transparent: true };
                        draw_tile_px(&mut img, 0, 0, &sample, icon.as_ref(), &opts, &f);
                        color_image([TILE as usize, TILE as usize], img.as_raw())
                    })
                    .collect();
                *out.lock().unwrap() = Some(imgs);
                ctx2.request_repaint();
            });
        }
        if let Some(imgs) = self.pending.lock().unwrap().take() {
            self.textures = imgs
                .into_iter()
                .enumerate()
                .map(|(i, im)| ctx.load_texture(format!("style-preview-{i}"), im, egui::TextureOptions::LINEAR))
                .collect();
        }
    }
}

// ---------------------------------------------------------------------------
// The export window
// ---------------------------------------------------------------------------

pub struct ExportUi {
    pub open: bool,
    pub autostart: bool,
    job: Option<ExportJob>,
    /// When the export settings last changed (for debouncing re-renders).
    pending: Option<f64>,
    /// Where the export window opens (set once per open, so it isn't pinned).
    vp_rect: Option<Rect>,
    focus_frames: u8,
    /// Corners of the (current) export window rounded yet.
    rounded: bool,
    pub shot: Option<crate::Shot>,
    styles: StylePreviews,
}

impl ExportUi {
    pub fn new(autostart: bool, shot: Option<crate::Shot>) -> Self {
        Self {
            open: false,
            autostart,
            job: None,
            pending: None,
            vp_rect: None,
            focus_frames: 0,
            rounded: false,
            shot,
            styles: StylePreviews::default(),
        }
    }

    /// Export runs in its own OS window (movable outside the app, even to
    /// another monitor). Changing a setting (or the tab, filters or search
    /// behind it) re-renders the preview automatically.
    pub fn show(&mut self, ctx: &egui::Context, l: &Locker, s: &mut Settings, f: &Filters, list: &[usize]) {
        if std::mem::take(&mut self.autostart) {
            self.open = true;
        }
        if !self.open {
            if let Some(job) = self.job.take() {
                job.cancel.store(true, Ordering::Relaxed);
            }
            self.pending = None;
            self.vp_rect = None;
            self.rounded = false;
            return;
        }
        let title = category_title(f.typ.as_deref(), f.favorites_only);
        let params = ExportParams {
            per_image: s.export_per_image.max(1),
            by_rarity: s.export_by_rarity,
            opts: RenderOpts {
                style: s.export_style,
                names: s.export_names,
                footer: s.export_footer,
                transparent: s.export_transparent,
            },
            list_sig: list_sig(list),
        };
        let now = ctx.input(|i| i.time);
        let stale = self.job.as_ref().map_or(true, |j| j.params != params);
        if stale && !list.is_empty() {
            let since = *self.pending.get_or_insert(now);
            if self.job.is_none() || now - since > 0.35 {
                // Keep what's on screen to show (dimmed) until each image is redrawn:
                // the old job's images, gaps filled from the one before it.
                let prev = self.job.take().and_then(|old| {
                    old.cancel.store(true, Ordering::Relaxed);
                    let (mut tex, mut sizes, page) = (old.textures, old.sizes, old.page);
                    if let Some((ptex, psizes, _)) = old.prev {
                        for (i, (t, s)) in ptex.into_iter().zip(psizes).enumerate() {
                            if i < tex.len() && tex[i].is_none() {
                                (tex[i], sizes[i]) = (t, s);
                            }
                        }
                    }
                    tex.iter().any(Option::is_some).then_some((tex, sizes, page))
                });
                let items = export_items(l, list, s.export_by_rarity);
                let mut job = start_export(items, params, s.accent, title.clone(), l.display_name.clone());
                if let Some(p) = &prev {
                    job.page = p.2.min(job.textures.len() - 1);
                }
                job.prev = prev;
                self.job = Some(job);
                self.pending = None;
            } else {
                ctx.request_repaint();
            }
        } else if !stale {
            self.pending = None;
        }

        // Turn each finished image into a texture as soon as it's ready.
        if let Some(job) = self.job.as_mut() {
            let status = job.status.clone();
            let mut st = status.lock().unwrap();
            for (i, page) in st.pages.iter_mut().enumerate() {
                if let (Some(page), Some(None)) = (page, job.textures.get(i)) {
                    if let Some(img) = page.preview.take() {
                        job.textures[i] = Some(ctx.load_texture(format!("export-page-{i}"), img, egui::TextureOptions::LINEAR));
                        job.sizes[i] = page.size;
                    }
                }
            }
            if st.complete() {
                job.prev = None;
            } else if st.failed.is_none() {
                ctx.request_repaint();
            }
        }

        // Sample item for the style previews: the first one with an icon.
        let sample = export_items(l, &list[..list.len().min(64)], s.export_by_rarity)
            .into_iter()
            .find(|i| i.url.is_some());
        self.styles.update(ctx, sample, s.export_names);

        // Dev/preview switch: draw the export window inside the main window
        // (for environments where a second native window can't be opened).
        if std::env::var("FNLD_EXPORT_SCREEN").is_ok() {
            let count = list.len();
            self.window_contents(ctx, s, f, &title, count);
            return;
        }
        if self.vp_rect.is_none() {
            self.focus_frames = 3;
        }
        let rect = *self.vp_rect.get_or_insert_with(|| {
            let main = ctx.input(|i| i.viewport().outer_rect).unwrap_or(ctx.screen_rect());
            let size = vec2((main.width() * 0.9).clamp(860.0, 1400.0), (main.height() * 0.92).clamp(560.0, 900.0));
            Rect::from_center_size(main.center(), size)
        });
        let win_title = format!("Export Locker Images · {title}");
        let builder = egui::ViewportBuilder::default()
            .with_title(win_title.clone())
            .with_position(rect.min)
            .with_inner_size(rect.size())
            .with_min_inner_size([860.0, 560.0])
            .with_decorations(false)
            .with_resizable(true)
            .with_icon(std::sync::Arc::new(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default(),
            ))
            .with_active(true);

        let mut close = false;
        let count = list.len();
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("export_window"), builder, |ctx, class| {
            if class == egui::ViewportClass::Embedded {
                let mut open = true;
                egui::Window::new("Export Locker Images")
                    .id(egui::Id::new("export_window_embedded"))
                    .collapsible(false)
                    .resizable(true)
                    .default_size(rect.size())
                    .open(&mut open)
                    .show(ctx, |ui| self.body(ui, s, f, &title, count));
                close |= !open;
                return;
            }
            if ctx.input(|i| i.viewport().close_requested()) {
                close = true;
            }
            if !self.rounded {
                self.rounded = crate::window_style::round_corners_by_title(&win_title);
            }
            if self.focus_frames > 0 {
                self.focus_frames -= 1;
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            crate::run_shot(ctx, &mut self.shot, false);
            close |= self.window_contents(ctx, s, f, &title, count);
        });
        if close {
            self.open = false;
        }
    }

    /// Title bar + body of the export window. Returns true when closed.
    fn window_contents(&mut self, ctx: &egui::Context, s: &mut Settings, f: &Filters, title: &str, count: usize) -> bool {
        let t2 = title.to_string();
        let close = title_bar(ctx, "export", |ui| {
            label(ui, I_IMAGES, regular(16.0), accent());
            label(ui, "Export Locker Images", semibold(13.5), TEXT);
            label(ui, format!("·  {t2}  ·  {} items", thousands(count)), regular(13.0), TEXT3);
        });
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(WIN))
            .show(ctx, |ui| self.body(ui, s, f, title, count));
        resize_grip(ctx, "export");
        close
    }

    fn body(&mut self, ui: &mut egui::Ui, s: &mut Settings, f: &Filters, title: &str, count: usize) {
        let full = ui.max_rect();
        let left = Rect::from_min_max(full.min, pos2(full.left() + 330.0, full.bottom()));
        let stage = Rect::from_min_max(pos2(left.right(), full.top()), full.max + vec2(2.0, 2.0));
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(left.shrink2(vec2(12.0, 8.0))), |ui| {
            self.options(ui, s, f, title, count);
        });
        let p = ui.painter();
        p.rect(stage, Rounding { nw: 12.0, ..Default::default() }, CONTENT, Stroke::new(1.0_f32, CONTENT_BORDER));
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(stage.shrink(1.0)), |ui| {
            self.stage(ui);
        });
    }

    /// Options column: settings scroll if the window is short; Save stays
    /// pinned at the bottom.
    fn options(&mut self, ui: &mut egui::Ui, s: &mut Settings, f: &Filters, title: &str, count: usize) {
        let full = ui.max_rect();
        let w = full.width();
        let save_h = 42.0 + 6.0 + 18.0;
        let top = Rect::from_min_max(full.min, pos2(full.right(), full.bottom() - save_h - 10.0));
        let bottom = Rect::from_min_max(pos2(full.left(), full.bottom() - save_h), full.max);
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(top));
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .show(&mut c, |ui| self.option_cards(ui, s, f, title, count, w));
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(bottom).layout(egui::Layout::top_down(egui::Align::Min)));
        c.spacing_mut().item_spacing.y = 6.0;
        self.save_row(&mut c, w);
        self.saved_line(&mut c);
    }

    fn option_cards(&mut self, ui: &mut egui::Ui, s: &mut Settings, f: &Filters, title: &str, count: usize, w: f32) {
        ui.spacing_mut().item_spacing.y = 10.0;
        // --- source
        card().inner_margin(Margin::same(14.0)).show(ui, |ui| {
            ui.set_width(w - 28.0);
            label(ui, "Source", regular(12.5), TEXT3);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                ui.painter().rect_filled(r, Rounding::same(9.0), tint(accent(), 46));
                let glyph = f.typ.as_deref().map(type_icon).unwrap_or(if f.favorites_only { I_HEART } else { I_GRID });
                center_text(ui.painter(), r.center(), glyph, regular(18.0), accent_light());
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    label(ui, title, semibold(14.5), TEXT);
                    let mut sub = format!("{} items", thousands(count));
                    if f.any() {
                        sub.push_str(" · current tab + filters");
                    } else {
                        sub.push_str(" · current tab");
                    }
                    label(ui, sub, regular(12.5), TEXT3);
                });
            });
        });
        // --- per image
        card().inner_margin(Margin::same(14.0)).show(ui, |ui| {
            ui.set_width(w - 28.0);
            ui.horizontal(|ui| {
                label(ui, "Per image", regular(12.5), TEXT3);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    label(ui, s.export_per_image.to_string(), semibold(13.5), TEXT);
                });
            });
            per_image_slider(ui, &mut s.export_per_image, count.max(1));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (lbl, n) in [("25", 25), ("50", 50), ("100", 100), ("200", 200), ("All", count.max(1))] {
                    if Btn::new(None, Some(lbl))
                        .size(vec2(44.0, 26.0))
                        .font(regular(12.5))
                        .on(s.export_per_image == n)
                        .show(ui)
                        .clicked()
                    {
                        s.export_per_image = n;
                    }
                }
            });
            let per = s.export_per_image.max(1);
            let pages = count.div_ceil(per).max(1);
            let split = if pages <= 4 {
                let sizes: Vec<String> = (0..pages).map(|p| (count - p * per).min(per).to_string()).collect();
                format!(" ({})", sizes.join(" · "))
            } else {
                String::new()
            };
            label(
                ui,
                format!("{} items → {pages} image{}{split}", thousands(count), if pages == 1 { "" } else { "s" }),
                regular(12.0),
                TEXT3,
            );
        });
        // --- toggles
        card().inner_margin(Margin::symmetric(14.0, 6.0)).show(ui, |ui| {
            ui.set_width(w - 28.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            switch_row(ui, "Order by rarity", &mut s.export_by_rarity);
            switch_row(ui, "Show names", &mut s.export_names);
            switch_row(ui, "Footer (date + app name)", &mut s.export_footer);
            switch_row(ui, "Transparent background", &mut s.export_transparent);
        });
        // --- icon style
        card().inner_margin(Margin::same(14.0)).show(ui, |ui| {
            ui.set_width(w - 28.0);
            label(ui, "Icon style", regular(12.5), TEXT3);
            let cw = (ui.available_width() - 8.0) / 2.0;
            for row in IconStyle::ALL.chunks(2) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    for &st in row {
                        let idx = IconStyle::ALL.iter().position(|x| *x == st).unwrap_or(0);
                        if style_card(ui, cw, st, s.export_style == st, self.styles.textures.get(idx)) {
                            s.export_style = st;
                        }
                    }
                });
            }
        });
    }

    fn saved_line(&mut self, ui: &mut egui::Ui) {
        let Some(job) = self.job.as_ref() else { return };
        ui.horizontal(|ui| match &job.saved {
            Some(Ok((dir, files))) => {
                label(ui, format!("{I_CHECK} Saved {files} image{}", if *files == 1 { "" } else { "s" }), regular(12.5), OK);
                if ui.link(format!("{I_FOLDER} Open folder")).clicked() {
                    open_folder(dir);
                }
            }
            Some(Err(e)) => {
                ui.add(egui::Label::new(egui::RichText::new(e).color(Color32::from_rgb(240, 110, 110)).size(12.5)).wrap());
            }
            None => {
                label(ui, "Saved to the exports folder next to cosmetics.json", regular(12.0), TEXT3);
            }
        });
    }

    fn save_row(&mut self, ui: &mut egui::Ui, w: f32) {
        let Some(job) = self.job.as_mut() else { return };
        let status = job.status.clone();
        let guard = status.lock().unwrap();
        let ready = guard.complete();
        let n = job.textures.len().max(1);
        let page = job.page;
        let page_ready = guard.pages.get(page).is_some_and(Option::is_some);
        let mut save_all = false;
        let mut save_current = false;
        ui.allocate_ui_with_layout(vec2(w, 42.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let label_txt = if n == 1 { "Save Image".to_string() } else { format!("Save {n} Images") };
            save_all = Btn::text(I_SAVE, &label_txt)
                .accent()
                .size(vec2(w - 50.0, 42.0))
                .enabled(ready)
                .show(ui)
                .clicked();
            let more = Btn::icon(I_CHEVRON_DOWN).size(vec2(42.0, 42.0)).show(ui);
            let id = ui.make_persistent_id("save_more");
            if more.clicked() {
                ui.memory_mut(|m| m.toggle_popup(id));
            }
            egui::popup::popup_above_or_below_widget(
                ui,
                id,
                &more,
                egui::AboveOrBelow::Above,
                egui::PopupCloseBehavior::CloseOnClick,
                |ui| {
                    ui.set_min_width(200.0);
                    let current = egui::Button::new(format!("{I_IMAGE}  Save current image ({})", page + 1));
                    if ui.add_enabled(page_ready, current).clicked() {
                        save_current = true;
                    }
                    if ui.button(format!("{I_FOLDER}  Open exports folder")).clicked() {
                        let dir = std::env::current_dir().unwrap_or_default().join("exports");
                        let _ = std::fs::create_dir_all(&dir);
                        open_folder(&dir);
                    }
                },
            );
        });
        let pages = &guard.pages;
        if save_current && page_ready {
            let pick = vec![(page + 1, pages[page].as_ref().map_or(&[][..], |p| p.png.as_slice()))];
            job.saved = Some(save_pages(&pick, pages.len(), &job.title));
        } else if save_all && ready {
            let pick: Vec<(usize, &[u8])> = pages.iter().flatten().enumerate().map(|(i, p)| (i + 1, p.png.as_slice())).collect();
            job.saved = Some(save_pages(&pick, pages.len(), &job.title));
        }
    }

    /// The preview: fits by default; scroll zooms toward the cursor, drag
    /// pans, double-click fits again. Page thumbnails float at the bottom.
    fn stage(&mut self, ui: &mut egui::Ui) {
        let area = ui.max_rect();
        let Some(job) = self.job.as_mut() else {
            center_text(ui.painter(), area.center(), "Nothing to export with these filters.", regular(14.0), TEXT3);
            return;
        };
        let (failed, done, complete) = {
            let st = job.status.lock().unwrap();
            (st.failed.clone(), st.done(), st.complete())
        };
        if let Some(e) = failed {
            center_text(ui.painter(), area.center(), &format!("Couldn't build the images: {e}"), regular(14.0), DANGER_TEXT);
            return;
        }
        let n = job.textures.len().max(1);
        let fetched = job.progress.load(Ordering::Relaxed).min(job.total);
        let progress = (!complete).then(|| {
            let frac = 0.85 * fetched as f32 / job.total.max(1) as f32 + 0.15 * done as f32 / n as f32;
            let text = if fetched < job.total {
                format!("Getting icons {} of {}", thousands(fetched), thousands(job.total))
            } else if n > 1 {
                format!("Drawing images · {done} of {n} ready")
            } else {
                "Drawing the image".to_string()
            };
            (frac, text)
        });
        if !complete {
            ui.ctx().request_repaint();
        }
        // What to show for each image: this render's, else the previous
        // render's (dimmed) until it's redrawn, else nothing yet.
        let shown: Vec<Option<(egui::TextureHandle, [u32; 2], bool)>> = (0..n)
            .map(|i| {
                if let Some(t) = job.textures.get(i).cloned().flatten() {
                    return Some((t, job.sizes[i], false));
                }
                let (pt, ps, _) = job.prev.as_ref()?;
                Some((pt.get(i).cloned().flatten()?, *ps.get(i)?, true))
            })
            .collect();

        let mut page = job.page.min(n - 1);
        let thumbs_h = if n > 1 { 92.0 } else { 0.0 };
        let view = Rect::from_min_max(area.min + vec2(24.0, 60.0), area.max - vec2(24.0, 20.0 + thumbs_h));

        // Status line (top-left).
        let info = match (&progress, &shown[page]) {
            (Some((_, t)), _) => format!("{t}…"),
            (None, Some((_, [w, h], _))) => format!("Image {} of {n}  ·  {w} × {h} px", page + 1),
            (None, None) => String::new(),
        };
        ui.painter().text(area.left_top() + vec2(24.0, 30.0), egui::Align2::LEFT_CENTER, info, regular(13.0), TEXT2);

        match shown[page].clone() {
            None => {
                // This image isn't drawn yet: progress in its place.
                let (frac, text) = progress.clone().unwrap_or((1.0, String::new()));
                let bar = Rect::from_center_size(view.center(), vec2(360.0, 6.0));
                let p = ui.painter();
                p.rect_filled(bar, Rounding::same(3.0), LAYER2);
                p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * frac.clamp(0.02, 1.0), 6.0)), Rounding::same(3.0), accent());
                center_text(p, bar.center() - vec2(0.0, 22.0), &text, regular(14.0), TEXT);
                if fetched < job.total {
                    center_text(p, bar.center() + vec2(0.0, 24.0), "Icons are cached, so the next preview is faster.", regular(12.5), TEXT3);
                }
            }
            Some((tex, [real_w, _], stale)) => {
                let real_w = real_w as f32;
                #[derive(Clone, Copy)]
                enum ZoomReq {
                    In,
                    Out,
                    Fit,
                    Actual,
                }
                let mut zoom_req: Option<ZoomReq> = None;
                let resp = ui.interact(view, egui::Id::new("export_preview"), Sense::click_and_drag());
                let tsize = tex.size_vec2();
                let fit = (view.width() / tsize.x).min(view.height() / tsize.y).min(1.0);
                let actual = (real_w / (tsize.x * fit)).max(1.0);
                let max_zoom = (actual * 4.0).max(8.0);
                let (mut zoom, mut pan) = (job.zoom.clamp(1.0, max_zoom), job.pan);

                // Toolbar (drawn first so its clicks are handled this frame).
                let tb = Rect::from_min_max(pos2(area.right() - 330.0, area.top() + 14.0), pos2(area.right() - 14.0, area.top() + 46.0));
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(tb).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if Btn::icon(I_ZOOM_IN).size(vec2(32.0, 32.0)).show(ui).on_hover_text("Zoom in").clicked() {
                        zoom_req = Some(ZoomReq::In);
                    }
                    Btn::new(None, Some(&format!("{:.0}%", job.zoom_pct))).size(vec2(58.0, 32.0)).font(regular(12.5)).show(ui);
                    if Btn::icon(I_ZOOM_OUT).size(vec2(32.0, 32.0)).show(ui).on_hover_text("Zoom out").clicked() {
                        zoom_req = Some(ZoomReq::Out);
                    }
                    if Btn::new(None, Some("1:1")).size(vec2(42.0, 32.0)).font(regular(12.5)).show(ui).on_hover_text("Actual size").clicked() {
                        zoom_req = Some(ZoomReq::Actual);
                    }
                    if Btn::text(I_FIT, "Fit").height(32.0).font(regular(12.5)).show(ui).on_hover_text("Fit (double-click the image)").clicked() {
                        zoom_req = Some(ZoomReq::Fit);
                    }
                });

                let zoom_about = |zoom: &mut f32, pan: &mut Vec2, new_zoom: f32, anchor: egui::Pos2| {
                    let rel = anchor - (view.center() + *pan);
                    *pan = (anchor - rel * (new_zoom / *zoom)) - view.center();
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
                    zoom_about(&mut zoom, &mut pan, t, view.center());
                }
                if resp.hovered() {
                    let (scroll, pinch, pointer) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta(), i.pointer.hover_pos()));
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
                let max_pan = ((disp - view.size()) * 0.5).max(Vec2::ZERO);
                pan = pan.clamp(-max_pan, max_pan);
                if zoom > 1.001 {
                    ui.ctx().set_cursor_icon(if resp.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
                }
                let img_rect = Rect::from_center_size(view.center() + pan, disp);
                let painter = ui.painter_at(view.expand(16.0));
                if zoom <= 1.001 {
                    painter.rect_filled(img_rect.translate(vec2(0.0, 10.0)).expand(6.0), Rounding::same(10.0), Color32::from_black_alpha(90));
                }
                painter.image(
                    tex.id(),
                    img_rect,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    if stale { Color32::from_gray(110) } else { Color32::WHITE },
                );
                job.zoom = zoom;
                job.pan = pan;
                job.zoom_pct = disp.x / real_w.max(1.0) * 100.0;
            }
        }

        // Image thumbnails (a placeholder for those not drawn yet).
        if n > 1 {
            let tw = 64.0;
            let strip_w = n.min(12) as f32 * (tw + 8.0) + 4.0;
            let strip = Rect::from_center_size(pos2(view.center().x, area.bottom() - 18.0 - 40.0), vec2(strip_w, 76.0));
            let p = ui.painter();
            p.rect_filled(strip, Rounding::same(12.0), Color32::from_rgba_unmultiplied(21, 22, 24, 240));
            p.rect_stroke(strip, Rounding::same(12.0), Stroke::new(1.0_f32, white_a(12)));
            for (i, item) in shown.iter().enumerate().take(12) {
                let r = Rect::from_min_size(strip.min + vec2(6.0 + i as f32 * (tw + 8.0), 6.0), vec2(tw, tw));
                let id = egui::Id::new(("export_thumb", i));
                let tr = ui.interact(r, id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                let sel = i == page;
                match item {
                    Some((t, _, stale)) => {
                        let a = if sel { 255 } else if tr.hovered() { 210 } else { 130 };
                        let a = if *stale { a / 2 } else { a };
                        let ts = t.size_vec2();
                        // Top part of the image, cropped to a square.
                        let uv_h = (ts.x / ts.y).min(1.0);
                        ui.painter().add(textured_rect(r, Rounding::same(8.0), white_a(a), t.id(), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, uv_h))));
                    }
                    None => {
                        ui.painter().rect_filled(r, Rounding::same(8.0), if tr.hovered() { BTN_HOVER } else { BTN });
                    }
                }
                if sel {
                    ui.painter().rect_stroke(r.expand(1.0), Rounding::same(9.0), Stroke::new(2.0_f32, accent()));
                }
                let lbl = format!("{} / {n}", i + 1);
                let lr = Rect::from_center_size(pos2(r.center().x, r.bottom() - 10.0), vec2(text_width(ui, &lbl, regular(11.0)) + 10.0, 16.0));
                ui.painter().rect_filled(lr, Rounding::same(4.0), Color32::from_black_alpha(170));
                center_text(ui.painter(), lr.center(), &lbl, regular(11.0), Color32::WHITE);
                if tr.clicked() {
                    page = i;
                }
            }
        }
        if page != job.page {
            job.zoom = 1.0;
            job.pan = Vec2::ZERO;
        }
        job.page = page;
        if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) && job.page + 1 < n {
            job.page += 1;
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) && job.page > 0 {
            job.page -= 1;
        }
    }
}

/// Accent track slider for "per image" (5 … list size, steps of 5).
fn per_image_slider(ui: &mut egui::Ui, value: &mut usize, max: usize) {
    let max = max.max(5);
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 22.0), Sense::click_and_drag());
    let track = Rect::from_center_size(rect.center(), vec2(w - 18.0, 6.0));
    if resp.dragged() || resp.clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            let t = ((p.x - track.left()) / track.width()).clamp(0.0, 1.0);
            let v = (5.0 + t * (max as f32 - 5.0)).round() as usize;
            *value = if v >= max { max } else { (v / 5 * 5).max(5) };
        }
    }
    let t = ((*value).min(max) as f32 - 5.0) / (max as f32 - 5.0).max(1.0);
    let p = ui.painter();
    p.rect_filled(track, Rounding::same(3.0), LAYER2);
    let x = track.left() + track.width() * t.clamp(0.0, 1.0);
    p.rect_filled(Rect::from_min_max(track.min, pos2(x, track.bottom())), Rounding::same(3.0), accent());
    p.circle_filled(pos2(x, track.center().y) + vec2(0.0, 1.5), 9.5, Color32::from_black_alpha(90));
    p.circle_filled(pos2(x, track.center().y), 9.0, Color32::WHITE);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand);
}

fn style_card(ui: &mut egui::Ui, w: f32, st: IconStyle, selected: bool, tex: Option<&egui::TextureHandle>) -> bool {
    let pic_s = (w - 8.0).min(118.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, pic_s + 30.0), Sense::click());
    let hov = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.1);
    let p = ui.painter();
    let fill = if selected { accent() } else { lerp_c(BTN, BTN_HOVER, hov) };
    p.rect_filled(rect, Rounding::same(10.0), fill);
    p.rect_stroke(rect.shrink(0.5), Rounding::same(10.0), Stroke::new(1.0_f32, if selected { accent_light() } else { BTN_BORDER }));
    let pic = Rect::from_min_size(pos2(rect.center().x - pic_s / 2.0, rect.top() + 4.0), Vec2::splat(pic_s));
    if st == IconStyle::NoBackground {
        // checkerboard behind transparent icons
        let n = 8;
        let c = pic.width() / n as f32;
        p.rect_filled(pic, Rounding::same(7.0), Color32::from_rgb(36, 36, 42));
        for yy in 0..n {
            for xx in 0..n {
                if (xx + yy) % 2 == 0 {
                    let r = Rect::from_min_size(pic.min + vec2(xx as f32 * c, yy as f32 * c), Vec2::splat(c));
                    p.rect_filled(r, Rounding::ZERO, Color32::from_rgb(44, 44, 52));
                }
            }
        }
        p.rect_stroke(pic.expand(1.0), Rounding::same(8.0), Stroke::new(2.0_f32, fill));
    }
    match tex {
        Some(t) => {
            p.add(textured_rect(pic, Rounding::same(7.0), Color32::WHITE, t.id(),
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),));
        }
        None => {
            p.rect_filled(pic, Rounding::same(7.0), white_a(10));
        }
    }
    center_text(
        p,
        pos2(rect.center().x, rect.bottom() - 11.0),
        st.label(),
        regular(12.0),
        if selected { Color32::WHITE } else { TEXT },
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}
