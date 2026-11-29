//! The main window: app sidebar, Home, Locker, List, Seasons and Settings.

use crate::data::*;
use crate::export::{self, ExportUi};
use crate::theme::*;
use crate::widgets::*;
use eframe::egui::{
    self, pos2, vec2, Align, Color32, Layout, Margin, Rect, Rounding, Sense, Stroke, Ui, Vec2,
};
use egui_extras::{Column, TableBuilder};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(PartialEq, Clone, Copy)]
pub enum View {
    Home,
    Locker,
    List,
    Seasons,
    Settings,
}

#[derive(Default)]
struct Banner {
    started: bool,
    pending: Arc<Mutex<Option<egui::ColorImage>>>,
    tex: Option<egui::TextureHandle>,
}

#[derive(Clone, Copy)]
struct GridLayout {
    cols: usize,
    /// Row height plus the gap between rows.
    step: f32,
    offset: f32,
    view_h: f32,
}

pub struct State {
    pub view: View,
    pub f: Filters,
    pub settings: Settings,
    saved_settings: Settings,
    favs: HashSet<String>,
    pub selected: Option<usize>,
    last_selected: Option<usize>,
    pub scroll_to_sel: bool,
    /// Grid layout of the last frame, used to keep the same items in view
    /// when the column count changes (details panel, window resize).
    grid_last: Option<GridLayout>,
    /// When the grid last re-flowed (time), for a short fade-in.
    grid_fade_from: Option<f64>,
    cache: Option<(u64, Vec<usize>)>,
    pub export: ExportUi,
    icon_save: Arc<Mutex<Option<Result<PathBuf, String>>>>,
    icon_save_for: Option<usize>,
    banner: Banner,
    pub reload: bool,
    focus_search: bool,
    /// Set while the "choose locker file" dialog is open; filled with the
    /// result (None = cancelled) when it closes.
    locker_pick: Option<LockerPick>,
    cache_size: CacheSize,
}

/// Size of the cache/ folder, measured (or cleared) on a background thread.
#[derive(Default)]
struct CacheSize {
    bytes: Arc<Mutex<Option<u64>>>,
    busy: Arc<std::sync::atomic::AtomicBool>,
    /// When it was last measured (app time).
    at: Option<f64>,
}

const CACHE_DIR: &str = "cache";

impl CacheSize {
    /// Measure in the background; with `clear`, delete the folder first.
    fn start(&mut self, ctx: &egui::Context, clear: bool) {
        use std::sync::atomic::Ordering;
        if self.busy.swap(true, Ordering::AcqRel) {
            return;
        }
        self.at = Some(ctx.input(|i| i.time));
        let (bytes, busy, ctx) = (self.bytes.clone(), self.busy.clone(), ctx.clone());
        std::thread::spawn(move || {
            if clear {
                let _ = std::fs::remove_dir_all(CACHE_DIR);
            }
            *bytes.lock().unwrap() = Some(dir_size(std::path::Path::new(CACHE_DIR)));
            busy.store(false, Ordering::Release);
            ctx.request_repaint();
        });
    }

    /// Current size, re-measured every few seconds while it's on screen.
    fn get(&mut self, ctx: &egui::Context) -> Option<u64> {
        let now = ctx.input(|i| i.time);
        if self.at.map_or(true, |t| now - t > 5.0) {
            self.start(ctx, false);
        }
        ctx.request_repaint_after(std::time::Duration::from_secs(5));
        *self.bytes.lock().unwrap()
    }

    fn busy(&self) -> bool {
        self.busy.load(std::sync::atomic::Ordering::Acquire)
    }
}

fn dir_size(dir: &std::path::Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    entries
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path()),
            Ok(_) => e.metadata().map_or(0, |m| m.len()),
            Err(_) => 0,
        })
        .sum()
}

/// "0 B", "512 KB", "84.3 MB", "1.2 GB".
fn human_bytes(b: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if b < 1024 {
        return format!("{b} B");
    }
    let mut v = b as f64 / 1024.0;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if v >= 100.0 || u == 0 {
        format!("{v:.0} {}", UNITS[u])
    } else {
        format!("{v:.1} {}", UNITS[u])
    }
}

type LockerPick = Arc<Mutex<Option<Option<PathBuf>>>>;

impl State {
    pub fn new(view: View, f: Filters, selected: Option<usize>, export: ExportUi, settings: Settings) -> Self {
        set_accent(settings.accent);
        Self {
            view,
            f,
            favs: settings.favorites.iter().cloned().collect(),
            saved_settings: settings.clone(),
            settings,
            selected,
            last_selected: selected,
            scroll_to_sel: selected.is_some(),
            grid_last: None,
            grid_fade_from: None,
            cache: None,
            export,
            icon_save: Arc::default(),
            icon_save_for: None,
            banner: Banner::default(),
            reload: false,
            focus_search: false,
            locker_pick: None,
            cache_size: CacheSize::default(),
        }
    }

    /// Open the file explorer to pick the locker JSON. Runs on its own thread
    /// so the app keeps drawing while the dialog is open.
    pub fn pick_locker_file(&mut self, ctx: &egui::Context) {
        if self.locker_pick.is_some() {
            return;
        }
        // Start where the current file is (or the app's folder).
        let current = std::path::absolute(self.settings.locker_path()).ok();
        let dir = current
            .as_deref()
            .and_then(|p| p.parent())
            .filter(|d| d.is_dir())
            .map(PathBuf::from)
            .or_else(|| std::env::current_dir().ok());
        let slot: LockerPick = Arc::default();
        let (out, ctx) = (slot.clone(), ctx.clone());
        std::thread::spawn(move || {
            let mut dialog = rfd::FileDialog::new()
                .set_title("Choose your locker file")
                .add_filter("Locker JSON", &["json"])
                .add_filter("All files", &["*"]);
            if let Some(d) = dir {
                dialog = dialog.set_directory(d);
            }
            *out.lock().unwrap() = Some(dialog.pick_file());
            ctx.request_repaint();
        });
        self.locker_pick = Some(slot);
    }

    pub fn picking_locker(&self) -> bool {
        self.locker_pick.is_some()
    }

    /// Apply the file picked in the dialog (if it closed this frame).
    pub fn poll_locker_pick(&mut self) {
        let done = match &self.locker_pick {
            Some(slot) => slot.lock().unwrap().take(),
            None => return,
        };
        let Some(picked) = done else { return };
        self.locker_pick = None;
        if let Some(path) = picked {
            self.settings.locker_custom = Some(path.to_string_lossy().into_owned());
            self.settings.locker_source = LockerSource::Custom;
            self.reload = true;
        }
    }

    /// Called after a reload: indices into the old locker are meaningless.
    pub fn reset_for_reload(&mut self) {
        self.selected = None;
        self.last_selected = None;
        self.grid_last = None;
        self.cache = None;
        self.banner = Banner::default();
    }

    /// Save the settings file when something in it changed.
    pub fn persist(&mut self, ctx: &egui::Context) {
        if self.settings != self.saved_settings {
            if self.settings.accent != self.saved_settings.accent {
                set_accent(self.settings.accent);
                install_visuals(ctx);
            }
            self.settings.save();
            self.saved_settings = self.settings.clone();
        }
    }

    pub fn list(&mut self, l: &Locker) -> Vec<usize> {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.f.hash(&mut h);
        self.settings.sort.hash(&mut h);
        self.settings.descending.hash(&mut h);
        self.settings.favorites.hash(&mut h);
        let key = h.finish();
        if self.cache.as_ref().map(|c| c.0) != Some(key) {
            let v = filtered(l, &self.f, self.settings.sort, self.settings.descending, &self.favs);
            self.cache = Some((key, v));
        }
        self.cache.as_ref().map(|c| c.1.clone()).unwrap_or_default()
    }

    fn is_fav(&self, it: &Item) -> bool {
        self.favs.contains(&it.template_id)
    }

    fn toggle_fav(&mut self, it: &Item) {
        if !self.favs.remove(&it.template_id) {
            self.favs.insert(it.template_id.clone());
        }
        let mut v: Vec<String> = self.favs.iter().cloned().collect();
        v.sort();
        self.settings.favorites = v;
    }

    fn open_locker(&mut self, typ: Option<&str>) {
        self.f = Filters { typ: typ.map(str::to_string), ..Default::default() };
        self.view = View::Locker;
    }

    fn select(&mut self, i: usize) {
        self.selected = Some(i);
        self.scroll_to_sel = true;
    }

    // -----------------------------------------------------------------------
    // App sidebar
    // -----------------------------------------------------------------------

    pub fn app_sidebar(&mut self, ctx: &egui::Context, l: &Locker, ix: &Index) {
        egui::SidePanel::left("app_sidebar")
            .exact_width(225.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::none().fill(WIN).inner_margin(Margin { left: 10.0, right: 10.0, top: 6.0, bottom: 16.0 }))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                caption(ui, "General");
                if side_item(ui, self.view == View::Home, I_HOME, "Home", None).clicked() {
                    self.view = View::Home;
                }
                caption(ui, "Library");
                let locker_on = self.view == View::Locker && !self.f.favorites_only;
                if side_item(ui, locker_on, I_GRID, "Locker", None).clicked() {
                    self.f.favorites_only = false;
                    self.view = View::Locker;
                }
                if side_item(ui, self.view == View::List, I_LIST, "List", None).clicked() {
                    self.view = View::List;
                }
                if side_item(ui, self.view == View::Seasons, I_SEASONS, "Seasons", None).clicked() {
                    self.view = View::Seasons;
                }
                let fav_on = self.view == View::Locker && self.f.favorites_only;
                let nf = self.favs.len();
                if side_item(ui, fav_on, I_HEART, "Favorites", (nf > 0).then_some(nf)).clicked() {
                    self.f = Filters { favorites_only: true, ..Default::default() };
                    self.view = View::Locker;
                }
                caption(ui, "Export");
                if side_item(ui, self.export.open, I_IMAGES, "Locker Images", None)
                    .on_hover_text("Turn the current tab and filters into shareable images")
                    .clicked()
                {
                    self.export.open = true;
                }
                if side_item(ui, self.view == View::Settings, I_SETTINGS, "Settings", None).clicked() {
                    self.view = View::Settings;
                }
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.horizontal(|ui| {
                        ui.add_space(6.0);
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::hover());
                        let avatar = ix
                            .newest
                            .iter()
                            .map(|&i| &l.items[i])
                            .find(|it| it.typ == "outfit" && it.small_url().is_some());
                        ui.painter().circle_filled(r.center(), 21.0, accent());
                        if let Some(it) = avatar {
                            item_picture(ui, r, it, false, Rounding::same(21.0));
                        }
                        ui.vertical(|ui| {
                            ui.add_space(2.0);
                            ui.spacing_mut().item_spacing.y = 1.0;
                            let name = if l.display_name.is_empty() { "My locker" } else { &l.display_name };
                            label(ui, name, semibold(14.0), TEXT);
                            label(ui, format!("{} cosmetics", thousands(ix.total)), regular(12.5), TEXT3);
                        });
                    });
                });
            });
    }

    // -----------------------------------------------------------------------
    // Content area frame
    // -----------------------------------------------------------------------

    pub fn content(&mut self, ctx: &egui::Context, l: &Locker, ix: &Index) {
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(WIN))
            .show(ctx, |ui| {
                let r = ui.max_rect();
                let area = Rect::from_min_max(r.min, r.max + vec2(2.0, 2.0));
                ui.painter().rect(area, Rounding { nw: 12.0, ..Default::default() }, CONTENT, Stroke::new(1.0_f32, CONTENT_BORDER));
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(r.shrink2(vec2(1.0, 1.0)).translate(vec2(1.0, 1.0))), |ui| {
                    ui.set_clip_rect(r);
                    match self.view {
                        View::Home => self.home(ui, l, ix),
                        View::Locker | View::List => self.library(ui, l, ix),
                        View::Seasons => self.seasons(ui, l, ix),
                        View::Settings => self.settings_view(ui, l),
                    }
                });
            });
    }

    // -----------------------------------------------------------------------
    // Locker / List
    // -----------------------------------------------------------------------

    fn library(&mut self, ui: &mut Ui, l: &Locker, ix: &Index) {
        let list = self.list(l);
        // Three columns laid out by hand: categories · grid/list · details.
        // The details column slides in from the right while something is selected.
        let full = ui.max_rect();
        let open = self.selected.is_some();
        let t = ui.ctx().animate_bool_with_time_and_easing(
            egui::Id::new("details_slide"),
            open,
            0.2,
            egui::emath::easing::cubic_out,
        );
        let det_w = 372.0;
        let cats = Rect::from_min_max(full.min, pos2(full.left() + 210.0, full.bottom()));
        let det = Rect::from_min_max(pos2(full.right() - det_w * t, full.top()), full.max);
        // The centre column takes its final width straight away (not the
        // animated one): the grid re-lays out once per open/close instead of on
        // every frame of the slide. Opening, the panel slides into the freed
        // space; closing, it slides out over the already-widened grid.
        let center_right = if open { full.right() - det_w } else { full.right() };
        let center = Rect::from_min_max(pos2(cats.right(), full.top()), pos2(center_right, full.bottom()));
        let column = |ui: &mut Ui, r: Rect, clip: Rect| {
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(Layout::top_down(Align::Min)));
            c.set_clip_rect(clip.intersect(full));
            c
        };

        let mut c = column(ui, Rect::from_min_max(cats.min + vec2(8.0, 8.0), cats.max - vec2(8.0, 10.0)), cats);
        self.categories(&mut c, l, ix);

        if self.selected.is_some() {
            self.last_selected = self.selected;
        }
        let shown = self.selected.or(self.last_selected);

        {
            let mut c = column(ui, Rect::from_min_max(center.min + vec2(4.0, 8.0), center.max - vec2(8.0, 8.0)), center);
            let ui = &mut c;
            self.toolbar(ui, l, ix, &list);
            ui.add_space(8.0);
            let rect = ui.available_rect_before_wrap();
            paint_card(ui, rect, 12.0);
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rect.shrink(8.0)), |ui| {
                if list.is_empty() {
                    self.empty_state(ui);
                } else if self.view == View::Locker {
                    self.grid(ui, l, &list);
                } else {
                    self.table(ui, l, &list);
                }
            });
        }

        // Drawn after the grid so that, while closing, it slides out on top of it.
        if t > 0.001 {
            ui.painter().with_clip_rect(full).rect_filled(det, Rounding::ZERO, CONTENT);
            let inner = Rect::from_min_size(det.min + vec2(4.0, 8.0), vec2(det_w - 12.0, det.height() - 16.0));
            let mut c = column(ui, inner, det);
            if let Some(i) = shown.filter(|&i| i < l.items.len()) {
                self.details(&mut c, l, ix, i);
            }
        }
    }

    fn categories(&mut self, ui: &mut Ui, l: &Locker, ix: &Index) {
        let _ = l;
        ui.spacing_mut().item_spacing.y = 2.0;
        let fav = self.f.favorites_only;
        let (all_label, all_count) = if fav { ("All favorites", self.favs.len()) } else { ("All", ix.total) };
        if side_item(ui, self.f.typ.is_none(), I_GRID, all_label, Some(all_count)).clicked() {
            self.f.typ = None;
        }
        egui::ScrollArea::vertical()
            .max_height(ui.available_height() - 84.0)
            .auto_shrink([false, true])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (key, label_txt, n) in &ix.types {
                    let sel = self.f.typ.as_deref() == Some(*key);
                    let count = if fav {
                        l.items.iter().filter(|i| i.typ == *key && self.favs.contains(&i.template_id)).count()
                    } else {
                        *n
                    };
                    if side_item(ui, sel, type_icon(key), label_txt, Some(count)).clicked() {
                        self.f.typ = Some((*key).to_string());
                    }
                }
            });
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            let w = ui.available_width();
            if Btn::text(I_IMAGES, "Export Images")
                .size(vec2(w, 34.0))
                .show(ui)
                .on_hover_text("Turn what's shown into locker images")
                .clicked()
            {
                self.export.open = true;
            }
            let names = self.settings.show_names;
            let (icon, txt) = if names { (I_EYE, "Show Names") } else { (I_EYE_OFF, "Names Hidden") };
            if Btn::text(icon, txt).size(vec2(w, 34.0)).on(names).show(ui).clicked() {
                self.settings.show_names = !names;
            }
        });
    }

    fn toolbar(&mut self, ui: &mut Ui, l: &Locker, ix: &Index, list: &[usize]) {
        let compact = ui.available_width() < 660.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if Btn::icon(I_DICE).show(ui).on_hover_text("Random cosmetic").clicked() && !list.is_empty() {
                let seed = ui.input(|i| (i.time * 1000.0) as usize);
                let pick = list[(seed.wrapping_mul(2654435761)) % list.len()];
                self.select(pick);
            }
            let desc = self.settings.descending;
            if Btn::icon(if desc { I_SORT_DESC } else { I_SORT_ASC })
                .show(ui)
                .on_hover_text(if desc { "Descending" } else { "Ascending" })
                .clicked()
            {
                self.settings.descending = !desc;
            }
            // sort menu
            let sort_btn = if compact {
                Btn::icon(I_SORT).show(ui).on_hover_text(format!("Sort: {}", self.settings.sort.label()))
            } else {
                Btn::text(I_SORT, self.settings.sort.label()).size(vec2(170.0, 34.0)).trailing(I_CHEVRON_DOWN).show(ui)
            };
            let sid = ui.make_persistent_id("sort_popup");
            if sort_btn.clicked() {
                ui.memory_mut(|m| m.toggle_popup(sid));
            }
            egui::popup_below_widget(ui, sid, &sort_btn, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                ui.set_min_width(170.0);
                for s in Sort::ALL {
                    if ui.selectable_label(self.settings.sort == s, s.label()).clicked() {
                        self.settings.sort = s;
                        self.settings.descending = s.default_descending();
                    }
                }
            });
            // filters menu
            let n = self.f.menu_count();
            let ftxt = if n > 0 { format!("Filters ({n})") } else { "Filters".to_string() };
            let filt_btn = if compact {
                Btn::icon(I_FILTER).on(n > 0).show(ui).on_hover_text(ftxt.clone())
            } else {
                Btn::text(I_FILTER, &ftxt).size(vec2(140.0, 34.0)).trailing(I_CHEVRON_DOWN).on(n > 0).show(ui)
            };
            let fid = ui.make_persistent_id("filter_popup");
            if filt_btn.clicked() {
                ui.memory_mut(|m| m.toggle_popup(fid));
            }
            egui::popup_below_widget(ui, fid, &filt_btn, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
                self.filter_menu(ui, ix);
            });
            // search
            let regex_w = 34.0;
            let sw = (ui.available_width() - regex_w - 8.0).max(60.0);
            self.search_box(ui, sw);
            if Btn::icon(I_REGEX)
                .on(self.f.regex)
                .show(ui)
                .on_hover_text("Search with a regular expression")
                .clicked()
            {
                self.f.regex = !self.f.regex;
            }
        });
        let _ = l;
    }

    fn search_box(&mut self, ui: &mut Ui, w: f32) {
        let (rect, _) = ui.allocate_exact_size(vec2(w, 34.0), Sense::hover());
        let bad_regex = self.f.regex
            && !self.f.search.trim().is_empty()
            && regex::Regex::new(self.f.search.trim()).is_err();
        let p = ui.painter();
        p.rect_filled(rect, Rounding::same(8.0), BTN);
        let border = if bad_regex { Color32::from_rgb(200, 70, 70) } else { BTN_BORDER };
        p.rect_stroke(rect.shrink(0.5), Rounding::same(8.0), Stroke::new(1.0_f32, border));
        p.text(pos2(rect.left() + 13.0, rect.center().y), egui::Align2::LEFT_CENTER, I_SEARCH, regular(15.5), TEXT3);
        let inner = Rect::from_min_max(pos2(rect.left() + 36.0, rect.top()), pos2(rect.right() - 30.0, rect.bottom()));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(Layout::left_to_right(Align::Center)));
        let te = child.add(
            egui::TextEdit::singleline(&mut self.f.search)
                .hint_text(egui::RichText::new("Search").color(TEXT3))
                .frame(false)
                .desired_width(inner.width())
                .font(regular(14.0))
                .vertical_align(Align::Center),
        );
        if std::mem::take(&mut self.focus_search) {
            te.request_focus();
        }
        if !self.f.search.is_empty() {
            let cr = Rect::from_center_size(pos2(rect.right() - 16.0, rect.center().y), Vec2::splat(22.0));
            let c = ui.interact(cr, ui.id().with("clear_search"), Sense::click());
            let col = if c.hovered() { TEXT } else { TEXT3 };
            ui.painter().text(cr.center(), egui::Align2::CENTER_CENTER, I_CLOSE, regular(14.0), col);
            if c.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.f.search.clear();
            }
        }
    }

    fn filter_menu(&mut self, ui: &mut Ui, ix: &Index) {
        // Rarities as fortnite.gg shows them: a 3-column grid of slanted
        // image buttons, series · rarities · brands split by a thin line.
        ui.set_min_width(352.0);
        let w = ui.available_width().max(352.0);
        let gap = 10.0;
        let cw = ((w - 2.0 * gap) / 3.0).floor();
        ui.spacing_mut().item_spacing = vec2(gap, 9.0);
        let mut groups: Vec<(&str, Vec<&String>)> = Vec::new();
        for r in &ix.rarities {
            let g = rarity_group(r);
            match groups.last_mut() {
                Some((last, v)) if *last == g => v.push(r),
                _ => groups.push((g, vec![r])),
            }
        }
        ui.add_space(4.0);
        for (gi, (_, rs)) in groups.iter().enumerate() {
            if gi > 0 {
                let (line, _) = ui.allocate_exact_size(vec2(w, 1.0), Sense::hover());
                ui.painter().hline(line.x_range(), line.center().y, Stroke::new(1.0_f32, white_a(22)));
            }
            for row in rs.chunks(3) {
                ui.horizontal(|ui| {
                    ui.add_space(4.0);
                    for &r in row {
                        let mut on = self.f.rarities.contains(r);
                        let n = ix.rarity_counts.get(r).copied().unwrap_or(0);
                        let resp = rarity_chip(ui, &mut on, r, &rarity_label(r), vec2(cw - 4.0, 33.0))
                            .on_hover_text(format!("{} in your locker", thousands(n)));
                        if resp.changed() {
                            if on {
                                self.f.rarities.insert(r.clone());
                            } else {
                                self.f.rarities.remove(r);
                            }
                        }
                    }
                });
            }
        }
        ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
        ui.add_space(6.0);
        label(ui, "Season", regular(12.5), TEXT3);
        egui::ComboBox::from_id_salt("season_filter")
            .selected_text(self.f.season.as_deref().unwrap_or("All seasons"))
            .width(w - 4.0)
            .show_ui(ui, |ui| {
                if ui.selectable_label(self.f.season.is_none(), "All seasons").clicked() {
                    self.f.season = None;
                }
                for s in ix.seasons.iter().rev() {
                    let sel = self.f.season.as_deref() == Some(s.name.as_str());
                    if ui.selectable_label(sel, format!("{}  ({})", s.name, s.count)).clicked() {
                        self.f.season = Some(s.name.clone());
                    }
                }
            });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            check_row(ui, &mut self.f.favorites_only, "Favorites only", None, w - 66.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if Btn::new(None, Some("Clear")).height(28.0).enabled(self.f.menu_count() > 0).show(ui).clicked() {
                    self.f.rarities.clear();
                    self.f.season = None;
                }
            });
        });
    }

    fn empty_state(&mut self, ui: &mut Ui) {
        let r = ui.max_rect();
        let c = r.center() - vec2(0.0, 30.0);
        let p = ui.painter();
        center_text(p, c - vec2(0.0, 26.0), I_EMPTY, regular(32.0), TEXT3);
        let msg = if self.f.favorites_only && self.favs.is_empty() {
            "No favorites yet. Right-click a cosmetic or use the heart to add one."
        } else {
            "No cosmetics match your filters"
        };
        center_text(p, c + vec2(0.0, 10.0), msg, regular(15.0), TEXT2);
        let br = Rect::from_center_size(c + vec2(0.0, 52.0), vec2(130.0, 34.0));
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(br), |ui| {
            if Btn::new(None, Some("Clear filters")).size(br.size()).show(ui).clicked() {
                let keep_fav = self.f.favorites_only && !self.favs.is_empty();
                self.f = Filters { favorites_only: keep_fav, ..Default::default() };
            }
        });
    }

    fn grid(&mut self, ui: &mut Ui, l: &Locker, list: &[usize]) {
        let gap = 2.0;
        let avail = ui.available_width() - 6.0;
        let base = TILE_W * self.settings.tile_scale.clamp(0.6, 2.0);
        let cols = (((avail + gap) / (base + 8.0 + gap)).floor() as usize).max(1);
        // Distribute evenly: stretch tiles to fill the row.
        let w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32 - 8.0).floor();
        let show_names = self.settings.show_names;
        let row_h = w * TILE_H / TILE_W + 8.0 + if show_names { 20.0 } else { 0.0 };
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        let step = row_h + gap;
        let mut area = egui::ScrollArea::vertical().auto_shrink([false; 2]).id_salt("grid");
        if std::mem::take(&mut self.scroll_to_sel) {
            if let Some(pos) = self.selected.and_then(|s| list.iter().position(|&i| i == s)) {
                let row = (pos / cols) as f32;
                area = area.vertical_scroll_offset((row * step - row_h).max(0.0));
            }
        } else if let Some(prev) = self.grid_last.filter(|p| p.cols != cols) {
            // The column count changed (details panel opened/closed, window
            // resized). The scroll offset is in pixels, so left alone it would
            // now point at completely different items. Keep one item at the
            // same height on screen instead: the selected one if it was in
            // view, otherwise the first visible one.
            let row_y = |pos: usize| (pos / prev.cols) as f32 * prev.step - prev.offset;
            let in_view = |pos: &usize| {
                let y = row_y(*pos);
                y > -prev.step * 0.5 && y < prev.view_h - prev.step * 0.5
            };
            let anchor = self
                .selected
                .or(self.last_selected)
                .and_then(|s| list.iter().position(|&i| i == s))
                .filter(in_view)
                .map(|pos| (pos, row_y(pos)))
                .unwrap_or_else(|| {
                    let row = (prev.offset / prev.step).floor().max(0.0);
                    let hidden = prev.offset - row * prev.step;
                    (row as usize * prev.cols, -hidden * step / prev.step)
                });
            let (pos, screen_y) = anchor;
            area = area.vertical_scroll_offset(((pos / cols) as f32 * step - screen_y).max(0.0));
            self.grid_fade_from = Some(ui.input(|i| i.time));
        }
        // Short fade-in after a re-flow, so the new arrangement doesn't snap in.
        if let Some(t0) = self.grid_fade_from {
            let k = ((ui.input(|i| i.time) - t0) / 0.16).clamp(0.0, 1.0) as f32;
            if k < 1.0 {
                ui.multiply_opacity(0.65 + 0.35 * egui::emath::easing::quadratic_out(k));
                ui.ctx().request_repaint();
            } else {
                self.grid_fade_from = None;
            }
        }
        let mut clicked = None;
        let mut fav_toggle = None;
        let out = area.show_rows(ui, row_h, list.len().div_ceil(cols), |ui, range| {
            for r in range {
                ui.horizontal(|ui| {
                    for &i in list.iter().skip(r * cols).take(cols) {
                        let it = &l.items[i];
                        let t = draw_tile(ui, it, w, show_names, self.selected == Some(i), self.is_fav(it));
                        if t.clicked {
                            clicked = Some(i);
                        }
                        if t.secondary {
                            fav_toggle = Some(i);
                        }
                        if t.double_clicked {
                            if let Some(u) = it.big_url() {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(u));
                            }
                        }
                    }
                });
            }
        });
        self.grid_last = Some(GridLayout { cols, step, offset: out.state.offset.y, view_h: out.inner_rect.height() });
        if let Some(i) = clicked {
            self.selected = if self.selected == Some(i) { None } else { Some(i) };
        }
        if let Some(i) = fav_toggle {
            self.toggle_fav(&l.items[i]);
        }
    }

    fn header_cell(&mut self, ui: &mut Ui, text: &str, sort: Sort) {
        let active = self.settings.sort == sort;
        let arrow = if !active { "" } else if self.settings.descending { " \u{e06d}" } else { " \u{e070}" };
        let resp = ui
            .add(
                egui::Label::new(
                    egui::RichText::new(format!("{text}{arrow}"))
                        .font(semibold(12.0))
                        .color(if active { TEXT } else { TEXT3 }),
                )
                .sense(Sense::click())
                .selectable(false),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            if active {
                self.settings.descending = !self.settings.descending;
            } else {
                self.settings.sort = sort;
                self.settings.descending = sort.default_descending();
            }
        }
    }

    fn table(&mut self, ui: &mut Ui, l: &Locker, list: &[usize]) {
        let mut clicked: Option<usize> = None;
        let mut fav_toggle: Option<usize> = None;
        ui.visuals_mut().selection.bg_fill = tint(accent(), 60);
        ui.visuals_mut().widgets.hovered.bg_fill = BTN_HOVER;
        let mut table = TableBuilder::new(ui)
            .striped(false)
            .resizable(false)
            .auto_shrink([false; 2])
            .sense(Sense::click())
            .cell_layout(Layout::left_to_right(Align::Center))
            .column(Column::exact(52.0))
            .column(Column::remainder().at_least(160.0))
            .column(Column::exact(120.0))
            .column(Column::exact(150.0))
            .column(Column::exact(170.0))
            .column(Column::exact(110.0))
            .column(Column::exact(36.0));
        if std::mem::take(&mut self.scroll_to_sel) {
            if let Some(pos) = self.selected.and_then(|s| list.iter().position(|&i| i == s)) {
                table = table.scroll_to_row(pos, Some(Align::Center));
            }
        }
        table
            .header(32.0, |mut h| {
                h.col(|_| {});
                h.col(|ui| self.header_cell(ui, "NAME", Sort::Name));
                h.col(|ui| self.header_cell(ui, "TYPE", Sort::Type));
                h.col(|ui| self.header_cell(ui, "RARITY", Sort::Rarity));
                h.col(|ui| self.header_cell(ui, "SEASON", Sort::Season));
                h.col(|ui| self.header_cell(ui, "ADDED", Sort::Added));
                h.col(|_| {});
            })
            .body(|body| {
                body.rows(50.0, list.len(), |mut row| {
                    let i = list[row.index()];
                    let it = &l.items[i];
                    row.set_selected(self.selected == Some(i));
                    let mut hit = false;
                    let (_, r) = row.col(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(36.0, 42.0), Sense::hover());
                        item_picture(ui, rect, it, false, Rounding::same(6.0));
                    });
                    hit |= r.clicked();
                    let (_, r) = row.col(|ui| {
                        ui.add(egui::Label::new(egui::RichText::new(&it.name).font(semibold(14.0)).color(TEXT)).selectable(false).truncate());
                    });
                    hit |= r.clicked();
                    let (_, r) = row.col(|ui| {
                        label(ui, type_singular(&it.typ), regular(13.5), TEXT2);
                    });
                    hit |= r.clicked();
                    let (_, r) = row.col(|ui| {
                        let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                        ui.painter().rect_filled(dot, Rounding::same(3.0), rarity_color(&it.rarity));
                        label(ui, rarity_label(&it.rarity), regular(13.5), TEXT);
                    });
                    hit |= r.clicked();
                    let (_, r) = row.col(|ui| {
                        ui.add(egui::Label::new(egui::RichText::new(&it.season).font(regular(13.5)).color(TEXT2)).selectable(false).truncate());
                    });
                    hit |= r.clicked();
                    let (_, r) = row.col(|ui| {
                        label(ui, it.added_date(), regular(13.0), TEXT2);
                    });
                    hit |= r.clicked();
                    let (_, r) = row.col(|ui| {
                        let fav = self.favs.contains(&it.template_id);
                        let resp = ui.add(
                            egui::Label::new(egui::RichText::new(I_HEART).font(regular(15.0)).color(if fav { FAV } else { tint(TEXT3, 90) }))
                                .sense(Sense::click())
                                .selectable(false),
                        );
                        if resp.on_hover_text(if fav { "Remove from favorites" } else { "Add to favorites" }).clicked() {
                            fav_toggle = Some(i);
                        }
                    });
                    if r.secondary_clicked() {
                        fav_toggle = Some(i);
                    }
                    if hit {
                        clicked = Some(i);
                    }
                });
            });
        if let Some(i) = clicked {
            self.selected = Some(i);
        }
        if let Some(i) = fav_toggle {
            self.toggle_fav(&l.items[i]);
        }
    }

    // -----------------------------------------------------------------------
    // Details panel
    // -----------------------------------------------------------------------

    fn details(&mut self, ui: &mut Ui, l: &Locker, ix: &Index, i: usize) {
        let it = &l.items[i];
        ui.spacing_mut().item_spacing.y = 8.0;
        let w = ui.available_width();
        // --- info card
        card().inner_margin(Margin::same(12.0)).show(ui, |ui| {
            ui.set_width(w - 24.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                let (pic, pr) = ui.allocate_exact_size(vec2(118.0, 148.0), Sense::click());
                item_picture(ui, pic, it, true, Rounding::same(8.0));
                if pr.on_hover_text("Double-click to open the full image").double_clicked() {
                    if let Some(u) = it.big_url() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(u));
                    }
                }
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let fav = self.is_fav(it);
                        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                            let hb = ui.add(
                                egui::Label::new(
                                    egui::RichText::new(if fav { I_HEART } else { I_HEART })
                                        .font(regular(17.0))
                                        .color(if fav { FAV } else { TEXT3 }),
                                )
                                .sense(Sense::click())
                                .selectable(false),
                            );
                            if hb
                                .on_hover_text(if fav { "Remove from favorites" } else { "Add to favorites (or right-click a tile)" })
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                self.toggle_fav(it);
                            }
                            ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
                                ui.add(egui::Label::new(egui::RichText::new(&it.name).font(semibold(16.5)).color(TEXT)).wrap());
                            });
                        });
                    });
                    let series = if is_series(&it.rarity) {
                        format!("{} Series", rarity_label(&it.rarity).trim_end_matches(" Series"))
                    } else {
                        rarity_label(&it.rarity)
                    };
                    label(ui, series, regular(12.5), TEXT2);
                    ui.add_space(4.0);
                    let desc = if it.season.is_empty() {
                        format!("{}.", type_singular(&it.typ))
                    } else {
                        format!("{} · introduced in {}.", type_singular(&it.typ), it.season)
                    };
                    ui.add(egui::Label::new(egui::RichText::new(desc).font(regular(13.0)).color(TEXT2)).wrap());
                });
            });
        });
        // --- rarity card
        card().inner_margin(Margin::same(12.0)).show(ui, |ui| {
            ui.set_width(w - 24.0);
            ui.vertical_centered(|ui| label(ui, "Rarity", semibold(14.0), TEXT));
            ui.add_space(2.0);
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::click());
            let hov = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.1);
            let p = ui.painter();
            p.rect_filled(r, Rounding::same(12.0), lerp_c(BTN, BTN_HOVER, hov));
            p.rect_stroke(r.shrink(0.5), Rounding::same(12.0), Stroke::new(1.0_f32, BTN_BORDER));
            let sw = Rect::from_min_size(r.min + vec2(7.0, 7.0), Vec2::splat(34.0));
            paint_rarity(ui, sw, &it.rarity, Rounding::same(8.0));
            let p = ui.painter();
            p.text(pos2(sw.right() + 12.0, r.top() + 16.0), egui::Align2::LEFT_CENTER, rarity_label(&it.rarity), regular(14.0), TEXT);
            let n = ix.rarity_counts.get(&it.rarity).copied().unwrap_or(0);
            p.text(pos2(sw.right() + 12.0, r.top() + 33.0), egui::Align2::LEFT_CENTER, format!("{} items in locker", thousands(n)), regular(12.0), TEXT3);
            p.text(pos2(r.right() - 16.0, r.center().y), egui::Align2::RIGHT_CENTER, I_CHEVRON_RIGHT, regular(16.0), TEXT2);
            if resp.on_hover_text(format!("Show all {}", rarity_label(&it.rarity))).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.f = Filters { rarities: [it.rarity.clone()].into_iter().collect(), ..Default::default() };
                self.view = View::Locker;
                self.scroll_to_sel = true;
            }
        });
        // --- facts
        let cw = (w - 8.0) / 2.0;
        let facts = [
            ("Type", type_singular(&it.typ).to_string(), false),
            ("Season", if it.season.is_empty() { "—".into() } else { short_season(&it.season) }, false),
            ("Added", if it.added_date().is_empty() { "—".into() } else { pretty_date(it.added_date()) }, false),
            ("ID", it.template_id.clone(), true),
        ];
        for pair in facts.chunks(2) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (k, v, mono) in pair {
                    let (r, resp) = ui.allocate_exact_size(vec2(cw, 54.0), Sense::click());
                    paint_card(ui, r, 12.0);
                    let p = ui.painter();
                    p.text(r.left_top() + vec2(12.0, 16.0), egui::Align2::LEFT_CENTER, *k, regular(11.5), TEXT3);
                    let font = if *mono { egui::FontId::monospace(11.5) } else { regular(13.5) };
                    let g = galley_trunc(ui, v, font, TEXT, cw - 24.0);
                    ui.painter().galley(r.left_top() + vec2(12.0, 28.0), g, TEXT);
                    if *mono {
                        let copied = resp.clicked();
                        resp.on_hover_text("Click to copy").on_hover_cursor(egui::CursorIcon::PointingHand);
                        if copied {
                            ui.ctx().copy_text(v.clone());
                        }
                    }
                }
            });
        }
        // --- same season
        let same: Vec<usize> = if it.season.is_empty() {
            Vec::new()
        } else {
            let mut v: Vec<usize> = (0..l.items.len())
                .filter(|&j| j != i && l.items[j].season == it.season && l.items[j].small_url().is_some())
                .collect();
            v.sort_by_key(|&j| (rarity_rank(&l.items[j].rarity), l.items[j].typ != it.typ));
            v.truncate(6);
            v
        };
        if !same.is_empty() {
            card().inner_margin(Margin::same(12.0)).show(ui, |ui| {
                ui.set_width(w - 24.0);
                ui.horizontal(|ui| {
                    label(ui, "Same season", semibold(14.0), TEXT);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.link(egui::RichText::new("See all").size(12.5)).clicked() {
                            self.f = Filters { season: Some(it.season.clone()), ..Default::default() };
                            self.view = View::Locker;
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for &j in &same {
                        let (r, resp) = ui.allocate_exact_size(Vec2::splat(48.0), Sense::click());
                        item_picture(ui, r, &l.items[j], false, Rounding::same(8.0));
                        if resp.hovered() {
                            ui.painter().rect_stroke(r, Rounding::same(8.0), Stroke::new(1.5_f32, Color32::WHITE));
                        }
                        if resp.on_hover_text(&l.items[j].name).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            self.select(j);
                        }
                    }
                });
            });
        }
        // --- actions (bottom)
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.allocate_ui_with_layout(vec2(w, 40.0), Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let busy = self.icon_save_for == Some(i) && self.icon_save.lock().unwrap().is_none();
                let main_w = w - 2.0 * 48.0;
                let save = Btn::text(I_FOLDER_DOWN, if busy { "Saving…" } else { "Save Icon" })
                    .accent()
                    .size(vec2(main_w, 40.0))
                    .enabled(it.big_url().is_some() && !busy)
                    .show(ui)
                    .on_hover_text("Save the full-size icon to exports/icons/");
                if save.clicked() {
                    if let Some(u) = it.big_url() {
                        self.icon_save_for = Some(i);
                        export::save_icon_async(it.template_id.clone(), it.name.clone(), u.to_string(), self.icon_save.clone());
                    }
                }
                if Btn::icon(I_COPY).size(vec2(40.0, 40.0)).show(ui).on_hover_text("Copy ID").clicked() {
                    ui.ctx().copy_text(it.template_id.clone());
                }
                if Btn::icon(I_OPEN)
                    .size(vec2(40.0, 40.0))
                    .enabled(it.big_url().is_some())
                    .show(ui)
                    .on_hover_text("Open image in browser")
                    .clicked()
                {
                    if let Some(u) = it.big_url() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(u));
                    }
                }
            });
            if self.icon_save_for == Some(i) {
                let st = self.icon_save.lock().unwrap();
                match &*st {
                    Some(Ok(path)) => {
                        let path = path.clone();
                        drop(st);
                        ui.horizontal(|ui| {
                            label(ui, format!("{I_CHECK} Saved"), regular(12.5), OK);
                            if ui.link(egui::RichText::new(format!("{I_FOLDER} Open folder")).size(12.5)).clicked() {
                                if let Some(dir) = path.parent() {
                                    export::open_folder(dir);
                                }
                            }
                        });
                    }
                    Some(Err(e)) => {
                        let e = e.clone();
                        drop(st);
                        label(ui, e, regular(12.5), Color32::from_rgb(240, 110, 110));
                    }
                    None => {
                        drop(st);
                        ui.ctx().request_repaint();
                    }
                }
            }
        });
    }

    // -----------------------------------------------------------------------
    // Home
    // -----------------------------------------------------------------------

    fn banner_items(l: &Locker, ix: &Index) -> Vec<usize> {
        let mut v: Vec<usize> = ix
            .newest
            .iter()
            .copied()
            .filter(|&i| l.items[i].typ == "outfit" && l.items[i].big_url().is_some())
            .take(3)
            .collect();
        if v.is_empty() {
            v = ix.newest.iter().copied().filter(|&i| l.items[i].big_url().is_some()).take(3).collect();
        }
        v
    }

    fn update_banner(&mut self, ctx: &egui::Context, l: &Locker, ix: &Index) {
        if !self.banner.started {
            self.banner.started = true;
            if let Some(&i) = Self::banner_items(l, ix).first() {
                let it = &l.items[i];
                let (id, url) = (it.template_id.clone(), it.big_url().unwrap_or_default().to_string());
                let out = self.banner.pending.clone();
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    if let Some(img) = export::fetch_big(&id, &url) {
                        // A very soft, darkened blur of the art for the banner.
                        let small = img.resize_exact(40, 40, image::imageops::FilterType::Triangle).to_rgba8();
                        let blurred = image::imageops::blur(&image::DynamicImage::ImageRgba8(small).to_rgb8(), 4.0);
                        let big = image::imageops::resize(&blurred, 320, 320, image::imageops::FilterType::Triangle);
                        let px: Vec<Color32> = big.pixels().map(|p| Color32::from_rgb(p[0], p[1], p[2])).collect();
                        *out.lock().unwrap() = Some(egui::ColorImage { size: [320, 320], pixels: px });
                        ctx.request_repaint();
                    }
                });
            }
        }
        if let Some(img) = self.banner.pending.lock().unwrap().take() {
            self.banner.tex = Some(ctx.load_texture("home-banner", img, egui::TextureOptions::LINEAR));
        }
    }

    fn home(&mut self, ui: &mut Ui, l: &Locker, ix: &Index) {
        self.update_banner(ui.ctx(), l, ix);
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            egui::Frame::none().inner_margin(Margin { left: 32.0, right: 32.0, top: 28.0, bottom: 24.0 }).show(ui, |ui| {
                let w = ui.available_width();
                ui.spacing_mut().item_spacing.y = 0.0;
                // --- hero
                let hero_h = 262.0;
                let (hero, _) = ui.allocate_exact_size(vec2(w, hero_h), Sense::hover());
                let stats_w = (w * 0.31).clamp(320.0, 440.0);
                let banner = Rect::from_min_max(hero.min, pos2(hero.right() - stats_w - 16.0, hero.bottom()));
                self.home_banner(ui, l, ix, banner);
                let stats = Rect::from_min_max(pos2(banner.right() + 16.0, hero.top()), hero.max);
                self.home_stats(ui, ix, stats);
                ui.add_space(26.0);
                // --- recently added
                self.section_title(ui, "Recently Added", Some("See all"), |s| {
                    s.f = Filters::default();
                    s.settings.sort = Sort::Added;
                    s.settings.descending = true;
                    s.view = View::Locker;
                });
                ui.add_space(12.0);
                let recent: Vec<usize> = ix
                    .newest
                    .iter()
                    .copied()
                    .filter(|&i| SHOWCASE_TYPES.contains(&l.items[i].typ.as_str()) && l.items[i].big_url().is_some())
                    .take(5)
                    .collect();
                let gap = 14.0;
                let cw = (w - gap * 4.0) / 5.0;
                let (row, _) = ui.allocate_exact_size(vec2(w, 252.0), Sense::hover());
                for (k, &i) in recent.iter().enumerate() {
                    let r = Rect::from_min_size(row.min + vec2(k as f32 * (cw + gap), 0.0), vec2(cw, 252.0));
                    self.news_card(ui, l, i, r);
                }
                ui.add_space(26.0);
                // --- categories
                self.section_title(ui, "Categories", None, |_| {});
                ui.add_space(12.0);
                let cols = 7usize;
                let gap = 10.0;
                let cw = (w - gap * (cols as f32 - 1.0)) / cols as f32;
                for chunk in ix.types.chunks(cols) {
                    let (row, _) = ui.allocate_exact_size(vec2(w, 60.0), Sense::hover());
                    for (k, (key, label_txt, n)) in chunk.iter().enumerate() {
                        let r = Rect::from_min_size(row.min + vec2(k as f32 * (cw + gap), 0.0), vec2(cw, 60.0));
                        let resp = ui.interact(r, egui::Id::new(("home_cat", *key)), Sense::click());
                        let hov = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.1);
                        let p = ui.painter();
                        p.rect_filled(r, Rounding::same(12.0), lerp_c(CARD_TOP, BTN_HOVER, hov));
                        p.rect_stroke(r, Rounding::same(12.0), Stroke::new(1.0_f32, white_a(9)));
                        p.text(pos2(r.left() + 28.0, r.center().y), egui::Align2::CENTER_CENTER, type_icon(key), regular(20.0), lerp_c(TEXT2, accent_light(), hov));
                        p.text(pos2(r.left() + 54.0, r.top() + 22.0), egui::Align2::LEFT_CENTER, thousands(*n), semibold(16.0), TEXT);
                        let g = galley_trunc(ui, label_txt, regular(12.0), TEXT3, cw - 62.0);
                        ui.painter().galley(pos2(r.left() + 54.0, r.top() + 32.0), g, TEXT3);
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            self.open_locker(Some(key));
                        }
                    }
                    ui.add_space(gap);
                }
            });
        });
    }

    fn section_title(&mut self, ui: &mut Ui, title: &str, link: Option<&str>, on_link: impl FnOnce(&mut Self)) {
        ui.horizontal(|ui| {
            label(ui, title, semibold(18.0), TEXT);
            if let Some(t) = link {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let r = ui.add(
                        egui::Label::new(egui::RichText::new(format!("{t}  {I_CHEVRON_RIGHT}")).font(regular(13.0)).color(TEXT2))
                            .sense(Sense::click())
                            .selectable(false),
                    );
                    if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        on_link(self);
                    }
                });
            }
        });
    }

    fn home_banner(&mut self, ui: &mut Ui, l: &Locker, ix: &Index, r: Rect) {
        let p = ui.painter_at(r);
        let rnd = Rounding::same(14.0);
        // background: blurred art, or the accent while it loads
        match &self.banner.tex {
            Some(t) => {
                p.add(textured_rect(r, rnd, Color32::from_gray(150), t.id(), cover_uv(r.size())));
            }
            None => {
                p.rect_filled(r, rnd, shade(accent(), 0.25));
            }
        }
        // characters on the right
        let items = Self::banner_items(l, ix);
        let ch = r.height() * 0.98;
        let order = [1usize, 0, 2];
        let mut x = r.right() - 16.0;
        let mut rects = Vec::new();
        for (k, &oi) in order.iter().enumerate().rev() {
            let _ = k;
            if let Some(&i) = items.get(oi) {
                let s = if oi == 0 { ch * 1.1 } else { ch * 0.92 };
                let rr = Rect::from_min_size(pos2(x - s, r.bottom() - s), Vec2::splat(s));
                x -= s * 0.62;
                rects.push((i, rr, oi));
            }
        }
        // draw back ones first, the newest (index 0) on top
        rects.sort_by_key(|(_, _, oi)| if *oi == 0 { 1 } else { 0 });
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
        child.set_clip_rect(r);
        for (i, rr, _) in &rects {
            if let Some(u) = l.items[*i].big_url() {
                mark_seen(child.ctx(), u);
                egui::Image::new(u).show_loading_spinner(false).paint_at(&mut child, *rr);
            }
        }
        // fade so the text stays readable
        let p = ui.painter_at(r);
        let dark = Color32::from_rgb(12, 12, 16);
        let mid = Rect::from_min_max(pos2(r.left() + r.width() * 0.34, r.top()), pos2(r.left() + r.width() * 0.62, r.bottom()));
        p.rect_filled(Rect::from_min_max(r.min, pos2(mid.left(), r.bottom())), Rounding::ZERO, tint(dark, 215));
        hgradient(&p, mid, tint(dark, 215), tint(dark, 0));
        // mask the corners back to the content colour (keeps the art inside the rounding)
        p.rect_stroke(r.expand(5.0), Rounding::same(19.0), Stroke::new(10.0_f32, CONTENT));
        p.rect_stroke(r, rnd, Stroke::new(1.0_f32, white_a(10)));

        // text + buttons
        let tx = r.left() + 32.0;
        let name = if l.display_name.is_empty() { "My".to_string() } else { format!("{}'s", l.display_name) };
        let g1 = ui.fonts(|f| f.layout_no_wrap(format!("{name} "), bold(38.0), Color32::WHITE));
        let ty = r.bottom() - 136.0;
        let w1 = g1.size().x;
        p.galley(pos2(tx, ty), g1, Color32::WHITE);
        p.text(pos2(tx + w1, ty), egui::Align2::LEFT_TOP, "Locker", bold(38.0), accent_light());
        let synced = l
            .fetched_at
            .as_deref()
            .map(|s| format!(" · synced {}, {}", pretty_date(s), s.get(11..16).unwrap_or("")))
            .unwrap_or_default();
        p.text(
            pos2(tx, ty + 52.0),
            egui::Align2::LEFT_TOP,
            format!("{} cosmetics{synced}", thousands(ix.total)),
            regular(14.0),
            TEXT2,
        );
        let br = Rect::from_min_size(pos2(tx, r.bottom() - 58.0), vec2(r.width() - 64.0, 36.0));
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(br).layout(Layout::left_to_right(Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if Btn::text(I_GRID, "Open Locker").accent().height(36.0).show(ui).clicked() {
                self.open_locker(None);
            }
            if Btn::text(I_REFRESH, "Reload JSON").height(36.0).show(ui).on_hover_text("Read cosmetics.json again").clicked() {
                self.reload = true;
            }
            if Btn::text(I_IMAGES, "Export Images").height(36.0).show(ui).clicked() {
                self.f = Filters::default();
                self.export.open = true;
            }
        });
    }

    fn home_stats(&mut self, ui: &mut Ui, ix: &Index, r: Rect) {
        let gap = 12.0;
        let cw = (r.width() - gap) / 2.0;
        let chh = (r.height() - gap) / 2.0;
        let peak = ix.peak_season();
        let stats = [
            (I_BOX, "Total cosmetics", thousands(ix.total), format!("across {} categories", ix.types.len())),
            (I_STAR, "Series items", thousands(ix.series_items), "Icon, Marvel, DC, Legends…".to_string()),
            (
                I_CAL_PLUS,
                if ix.latest_year.0.is_empty() { "Added" } else { "Added this year" },
                thousands(ix.latest_year.1),
                if ix.latest_added.is_empty() { String::new() } else { format!("latest: {}", pretty_date(&ix.latest_added)) },
            ),
            (
                I_FLAME,
                "Biggest season",
                peak.map(|s| thousands(s.count)).unwrap_or_else(|| "—".into()),
                peak.map(|s| s.name.clone()).unwrap_or_default(),
            ),
        ];
        for (k, (icon, lbl, big, sub)) in stats.iter().enumerate() {
            let c = Rect::from_min_size(r.min + vec2((k % 2) as f32 * (cw + gap), (k / 2) as f32 * (chh + gap)), vec2(cw, chh));
            paint_card(ui, c, 12.0);
            let p = ui.painter();
            p.text(c.left_top() + vec2(18.0, 24.0), egui::Align2::LEFT_CENTER, *icon, regular(14.0), accent_light());
            p.text(c.left_top() + vec2(38.0, 24.0), egui::Align2::LEFT_CENTER, *lbl, regular(12.5), TEXT3);
            p.text(c.left_top() + vec2(18.0, 46.0), egui::Align2::LEFT_TOP, big, bold(30.0), TEXT);
            let g = galley_trunc(ui, sub, regular(12.0), TEXT2, cw - 36.0);
            ui.painter().galley(pos2(c.left() + 18.0, c.bottom() - 26.0), g, TEXT2);
        }
    }

    fn news_card(&mut self, ui: &mut Ui, l: &Locker, i: usize, r: Rect) {
        let it = &l.items[i];
        let resp = ui.interact(r, egui::Id::new(("news", i)), Sense::click());
        let hov = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
        let p = ui.painter();
        p.rect_filled(r, Rounding::same(16.0), lerp_c(CARD_TOP, BTN, hov));
        let ban = Rect::from_min_size(r.min, vec2(r.width(), 176.0));
        let rnd = Rounding { nw: 16.0, ne: 16.0, sw: 0.0, se: 0.0 };
        paint_rarity(ui, ban, &it.rarity, rnd);
        if let Some(u) = it.big_url() {
            // top-biased crop: faces stay in view
            let ar = ban.width() / ban.height();
            let vh = (1.0 / ar).min(1.0);
            let uv = Rect::from_min_max(pos2(0.0, 0.04), pos2(1.0, 0.04 + vh));
            mark_seen(ui.ctx(), u);
            egui::Image::new(u).uv(uv).rounding(rnd).show_loading_spinner(false).paint_at(ui, ban);
        }
        let p = ui.painter();
        p.rect_stroke(r, Rounding::same(16.0), Stroke::new(1.0_f32, white_a((9.0 + 20.0 * hov) as u8)));
        let m = pos2(r.left() + 14.0, ban.bottom() + 12.0);
        p.text(m, egui::Align2::LEFT_TOP, type_singular(&it.typ).to_uppercase(), semibold(11.5), accent_light());
        p.text(pos2(r.right() - 14.0, m.y), egui::Align2::RIGHT_TOP, short_date(it.added_date()), regular(11.5), TEXT3);
        let g = galley_trunc(ui, &it.name, semibold(14.5), TEXT, r.width() - 28.0);
        ui.painter().galley(m + vec2(0.0, 20.0), g, TEXT);
        ui.painter().text(m + vec2(0.0, 41.0), egui::Align2::LEFT_TOP, rarity_label(&it.rarity), regular(12.5), TEXT2);
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.f = Filters::default();
            self.view = View::Locker;
            self.select(i);
        }
    }

    // -----------------------------------------------------------------------
    // Seasons
    // -----------------------------------------------------------------------

    fn seasons(&mut self, ui: &mut Ui, l: &Locker, ix: &Index) {
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            egui::Frame::none().inner_margin(Margin { left: 32.0, right: 32.0, top: 28.0, bottom: 24.0 }).show(ui, |ui| {
                let w = ui.available_width();
                label(ui, "Seasons", bold(26.0), TEXT);
                label(ui, format!("Your locker by the season each cosmetic was introduced · {} seasons", ix.seasons.len()), regular(14.0), TEXT2);
                ui.add_space(18.0);
                // group by chapter (newest chapter first, newest season first)
                let chapter_of = |name: &str| -> Option<u32> {
                    name.strip_prefix("Chapter ")?.split_whitespace().next()?.parse().ok()
                };
                let mut by_ch: std::collections::BTreeMap<std::cmp::Reverse<u32>, Vec<&SeasonInfo>> = Default::default();
                let mut other: Vec<&SeasonInfo> = Vec::new();
                for s in ix.seasons.iter().rev() {
                    match chapter_of(&s.name) {
                        Some(c) => by_ch.entry(std::cmp::Reverse(c)).or_default().push(s),
                        None => other.push(s),
                    }
                }
                let mut groups: Vec<(String, Vec<&SeasonInfo>)> =
                    by_ch.into_iter().map(|(c, v)| (format!("Chapter {}", c.0), v)).collect();
                if !other.is_empty() {
                    groups.push(("Other".into(), other));
                }
                let max = ix.seasons.iter().map(|s| s.count).max().unwrap_or(1).max(1);
                for (ch, seasons) in groups {
                    let total: usize = seasons.iter().map(|s| s.count).sum();
                    ui.horizontal(|ui| {
                        label(ui, &ch, semibold(18.0), TEXT);
                        label(ui, format!("{} items", thousands(total)), regular(13.0), TEXT3);
                    });
                    ui.add_space(10.0);
                    let cols = ((w + 12.0) / (260.0 + 12.0)).floor().max(1.0) as usize;
                    let cw = (w - 12.0 * (cols as f32 - 1.0)) / cols as f32;
                    for chunk in seasons.chunks(cols) {
                        let (row, _) = ui.allocate_exact_size(vec2(w, 112.0), Sense::hover());
                        for (k, s) in chunk.iter().enumerate() {
                            let r = Rect::from_min_size(row.min + vec2(k as f32 * (cw + 12.0), 0.0), vec2(cw, 112.0));
                            self.season_card(ui, l, s, r, max);
                        }
                        ui.add_space(12.0);
                    }
                    ui.add_space(14.0);
                }
            });
        });
    }

    fn season_card(&mut self, ui: &mut Ui, l: &Locker, s: &SeasonInfo, r: Rect, max: usize) {
        let resp = ui.interact(r, egui::Id::new(("season", s.num)), Sense::click());
        let hov = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.1);
        let p = ui.painter();
        p.rect_filled(r, Rounding::same(12.0), lerp_c(CARD_TOP, BTN, hov));
        p.rect_stroke(r, Rounding::same(12.0), Stroke::new(1.0_f32, white_a((9.0 + 18.0 * hov) as u8)));
        let title = s.name.split_once(" Season ").map(|(_, n)| format!("Season {n}")).unwrap_or_else(|| s.name.clone());
        p.text(r.left_top() + vec2(14.0, 14.0), egui::Align2::LEFT_TOP, title, semibold(15.0), TEXT);
        p.text(r.right_top() + vec2(-14.0, 15.0), egui::Align2::RIGHT_TOP, format!("{} item{}", thousands(s.count), if s.count == 1 { "" } else { "s" }), regular(12.5), TEXT3);
        let bar = Rect::from_min_size(r.left_top() + vec2(14.0, 40.0), vec2(r.width() - 28.0, 4.0));
        p.rect_filled(bar, Rounding::same(2.0), LAYER2);
        p.rect_filled(
            Rect::from_min_size(bar.min, vec2((bar.width() * s.count as f32 / max as f32).max(4.0), 4.0)),
            Rounding::same(2.0),
            accent(),
        );
        // best 5 items of the season
        let mut best: Vec<&Item> = l.items.iter().filter(|i| i.season == s.name && i.small_url().is_some()).collect();
        best.sort_by_key(|i| (rarity_rank(&i.rarity), i.typ != "outfit"));
        let sz = 46.0;
        for (k, it) in best.iter().take(((r.width() - 28.0 + 6.0) / (sz + 6.0)) as usize).enumerate() {
            let ir = Rect::from_min_size(pos2(r.left() + 14.0 + k as f32 * (sz + 6.0), r.bottom() - sz - 12.0), Vec2::splat(sz));
            item_picture(ui, ir, it, false, Rounding::same(8.0));
        }
        if resp.on_hover_text(format!("Show {} in the locker", s.name)).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.f = Filters { season: Some(s.name.clone()), ..Default::default() };
            self.view = View::Locker;
        }
    }

    // -----------------------------------------------------------------------
    // Settings
    // -----------------------------------------------------------------------

    fn settings_view(&mut self, ui: &mut Ui, l: &Locker) {
        let _ = l;
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            egui::Frame::none().inner_margin(Margin { left: 32.0, right: 32.0, top: 28.0, bottom: 24.0 }).show(ui, |ui| {
                let w = ui.available_width().min(720.0);
                ui.spacing_mut().item_spacing.y = 12.0;
                label(ui, "Settings", bold(26.0), TEXT);
                card().inner_margin(Margin::same(18.0)).show(ui, |ui| {
                    ui.set_width(w - 36.0);
                    label(ui, "Appearance", semibold(15.0), TEXT);
                    ui.horizontal(|ui| {
                        label(ui, "Accent colour", regular(14.0), TEXT);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            for (name, rgb) in ACCENTS.iter().rev() {
                                let (r, resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
                                let c = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                                ui.painter().circle_filled(r.center(), 11.0, c);
                                if self.settings.accent == *rgb {
                                    ui.painter().circle_stroke(r.center(), 13.0, Stroke::new(2.0_f32, Color32::WHITE));
                                }
                                if resp.on_hover_text(*name).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    self.settings.accent = *rgb;
                                }
                            }
                        });
                    });
                    ui.horizontal(|ui| {
                        label(ui, "Tile size", regular(14.0), TEXT);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.visuals_mut().slider_trailing_fill = true;
                            ui.visuals_mut().selection.bg_fill = accent();
                            ui.visuals_mut().widgets.inactive.bg_fill = Color32::WHITE;
                            ui.visuals_mut().widgets.hovered.bg_fill = Color32::WHITE;
                            ui.visuals_mut().widgets.active.bg_fill = Color32::WHITE;
                            ui.add(egui::Slider::new(&mut self.settings.tile_scale, 0.7..=1.8).show_value(false));
                            label(ui, format!("{:.0}%", self.settings.tile_scale * 100.0), regular(13.0), TEXT2);
                        });
                    });
                    switch_row(ui, "Show names under tiles", &mut self.settings.show_names);
                });
                card().inner_margin(Margin::same(18.0)).show(ui, |ui| {
                    ui.set_width(w - 36.0);
                    label(ui, "Data", semibold(15.0), TEXT);
                    self.locker_file_rows(ui);
                    ui.horizontal(|ui| {
                        label(ui, "Favorites", regular(14.0), TEXT);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if Btn::new(None, Some("Clear")).height(30.0).enabled(!self.favs.is_empty()).show(ui).clicked() {
                                self.favs.clear();
                                self.settings.favorites.clear();
                            }
                            label(ui, format!("{} saved", self.favs.len()), regular(13.0), TEXT2);
                        });
                    });
                    ui.horizontal(|ui| {
                        label(ui, "Icon cache", regular(14.0), TEXT);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let size = self.cache_size.get(ui.ctx());
                            let busy = self.cache_size.busy();
                            let clear = Btn::new(None, Some("Clear"))
                                .height(30.0)
                                .enabled(size.is_some_and(|b| b > 0) && !busy)
                                .show(ui)
                                .on_hover_text("Delete cache/ (icons download again when needed)");
                            if clear.clicked() {
                                self.cache_size.start(ui.ctx(), true);
                            }
                            let text = match size {
                                Some(b) => human_bytes(b),
                                None => "Measuring…".to_string(),
                            };
                            label(ui, text, regular(13.0), TEXT2).on_hover_text("Downloaded icons, kept in cache/ in the app folder");
                        });
                    });
                    label(ui, format!("Settings are saved to {SETTINGS_FILE}."), regular(12.5), TEXT3);
                });
                card().inner_margin(Margin::same(18.0)).show(ui, |ui| {
                    ui.set_width(w - 36.0);
                    label(ui, "About", semibold(15.0), TEXT);
                    label(ui, format!("FN Locker Display v{}", env!("CARGO_PKG_VERSION")), regular(14.0), TEXT);
                    label(
                        ui,
                        "Cosmetic data and images from fortnite-api.com. Icons: Lucide (ISC). Fonts: Inter, Anton (OFL). Not affiliated with Epic Games.",
                        regular(12.5),
                        TEXT3,
                    );
                });
            });
        });
    }

    /// Settings › Data › Locker file: Default (cosmetics.json) or a custom
    /// file picked in the file explorer.
    fn locker_file_rows(&mut self, ui: &mut Ui) {
        let from_cli = locker_path_arg().is_some();
        let picking = self.picking_locker();
        let source = self.settings.locker_source;
        ui.horizontal(|ui| {
            label(ui, "Locker file", regular(14.0), TEXT);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let custom = Btn::new(None, Some("Custom file"))
                    .on(source == LockerSource::Custom)
                    .height(30.0)
                    .enabled(!from_cli && !picking)
                    .show(ui)
                    .on_hover_text("Read a locker JSON you pick in the file explorer");
                if custom.clicked() && source != LockerSource::Custom {
                    if self.settings.locker_custom.is_some() {
                        self.settings.locker_source = LockerSource::Custom;
                        self.reload = true;
                    } else {
                        self.pick_locker_file(ui.ctx());
                    }
                }
                let default = Btn::new(None, Some("Default"))
                    .on(source == LockerSource::Default)
                    .height(30.0)
                    .enabled(!from_cli)
                    .show(ui)
                    .on_hover_text(format!("Read {DEFAULT_LOCKER} from the app folder"));
                if default.clicked() && source != LockerSource::Default {
                    self.settings.locker_source = LockerSource::Default;
                    self.reload = true;
                }
            });
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let path = self.settings.locker_path();
            let missing = !std::path::Path::new(&path).is_file();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if Btn::text(I_REFRESH, "Reload").height(30.0).show(ui).on_hover_text("Read the locker file again").clicked() {
                    self.reload = true;
                }
                let browse = Btn::text(I_FOLDER, if picking { "Choosing…" } else { "Browse…" })
                    .height(30.0)
                    .enabled(!from_cli && !picking)
                    .show(ui)
                    .on_hover_text("Pick a locker JSON in the file explorer");
                if browse.clicked() {
                    self.pick_locker_file(ui.ctx());
                }
                // The path, shortened from the left so the file name stays visible.
                let note = if from_cli {
                    " · set on the command line"
                } else if missing {
                    " · not found"
                } else {
                    ""
                };
                let max_w = ui.available_width() - text_width(ui, note, regular(12.5)) - 8.0;
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let shown = trim_left(ui, &path, egui::FontId::monospace(12.0), max_w);
                    let r = label(ui, shown, egui::FontId::monospace(12.0), if missing { DANGER_TEXT } else { TEXT2 });
                    r.on_hover_text(&path);
                    if !note.is_empty() {
                        label(ui, note, regular(12.5), if missing && !from_cli { DANGER_TEXT } else { TEXT3 });
                    }
                });
            });
        });
    }

    /// Global shortcuts: Esc closes the details panel, Ctrl+F focuses search.
    pub fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.selected = None;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
            if !matches!(self.view, View::Locker | View::List) {
                self.view = View::Locker;
            }
            self.focus_search = true;
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn human_bytes() {
        assert_eq!(super::human_bytes(0), "0 B");
        assert_eq!(super::human_bytes(1023), "1023 B");
        assert_eq!(super::human_bytes(1536), "2 KB");
        assert_eq!(super::human_bytes(88_400_000), "84.3 MB");
        assert_eq!(super::human_bytes(1_288_490_189), "1.2 GB");
    }
}
