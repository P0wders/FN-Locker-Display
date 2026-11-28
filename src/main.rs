// FN Locker Display — a virtualized Fortnite-locker gallery (egui).
// Reads cosmetics.json (from arg 1, or ./cosmetics.json) and shows a grid.
// Only on-screen rows request their images, so 2000+ items stay smooth.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{
    self, pos2, vec2, Color32, Rect, RichText, Rounding, Sense, Vec2,
};
use serde::Deserialize;

#[derive(Deserialize, Clone, Default)]
struct Images {
    icon: Option<String>,
    #[serde(rename = "smallIcon")]
    small_icon: Option<String>,
    #[serde(default)]
    #[allow(dead_code)] // kept for schema completeness; gallery uses smallIcon/icon
    featured: Option<String>,
}

#[derive(Deserialize, Clone)]
struct Item {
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

#[derive(Deserialize)]
struct Locker {
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    total: usize,
    #[serde(default)]
    items: Vec<Item>,
}

// Display order + pretty labels for the type chips.
const TYPE_ORDER: &[(&str, &str)] = &[
    ("outfit", "Outfits"),
    ("backpack", "Back Blings"),
    ("pickaxe", "Pickaxes"),
    ("glider", "Gliders"),
    ("emote", "Emotes"),
    ("contrail", "Contrails"),
    ("wrap", "Wraps"),
    ("loadingscreen", "Loading Screens"),
    ("music", "Music"),
    ("spray", "Sprays"),
    ("emoji", "Emoticons"),
    ("toy", "Toys"),
    ("petcarrier", "Pets"),
    ("pet", "Pets"),
    ("unknown", "Other"),
];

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
        "gaming" | "gaminglegends" => Color32::from_rgb(60, 70, 180),
        "starwars" => Color32::from_rgb(222, 196, 60),
        "shadow" | "dark" => Color32::from_rgb(190, 70, 200),
        "slurp" | "frozen" | "lava" => Color32::from_rgb(70, 190, 210),
        _ => Color32::from_rgb(120, 125, 132),
    }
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

const BG: Color32 = Color32::from_rgb(20, 20, 22);
const CARD_BG: Color32 = Color32::from_rgb(33, 33, 39);
const TEXT: Color32 = Color32::from_rgb(230, 230, 232);
const MUTED: Color32 = Color32::from_rgb(150, 150, 156);

struct App {
    locker: Option<Locker>,
    error: Option<String>,
    search: String,
    type_filter: Option<String>, // None = all
    rarity_filter: Option<String>, // None = all
    season_filter: Option<String>, // None = all
    sort: Sort,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        // Dark Fortnite-ish visuals.
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG;
        visuals.window_fill = BG;
        cc.egui_ctx.set_visuals(visuals);

        let path = std::env::args()
            .nth(1)
            .unwrap_or_else(|| "cosmetics.json".to_string());
        let (locker, error) = match std::fs::read_to_string(&path) {
            Ok(s) => match serde_json::from_str::<Locker>(&s) {
                Ok(l) => (Some(l), None),
                Err(e) => (None, Some(format!("Could not parse {path}: {e}"))),
            },
            Err(e) => (
                None,
                Some(format!("Could not open {path}: {e}\nRun this app in the folder that holds cosmetics.json, or pass its path as an argument.")),
            ),
        };
        Self {
            locker,
            error,
            search: String::new(),
            type_filter: None,
            rarity_filter: None,
            season_filter: None,
            sort: Sort::Type,
        }
    }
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

impl App {
    fn draw_card(&self, ui: &mut egui::Ui, it: &Item, col_w: f32, row_h: f32) {
        let (rect, resp) = ui.allocate_exact_size(vec2(col_w, row_h), Sense::hover());
        if !ui.is_rect_visible(rect) {
            return;
        }
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, Rounding::same(6.0), CARD_BG);

        let pad = 5.0;
        let img_sz = col_w - pad * 2.0;
        let img_rect = Rect::from_min_size(rect.min + vec2(pad, pad), Vec2::splat(img_sz));

        // Soft gray placeholder: shown while the image loads or if it's missing.
        // No spinner — the image simply fades in on top when ready.
        painter.rect_filled(img_rect, Rounding::same(4.0), Color32::from_rgb(40, 40, 47));

        let url = it.images.small_icon.as_ref().or(it.images.icon.as_ref());
        if let Some(u) = url {
            ui.put(
                img_rect,
                egui::Image::new(u.as_str())
                    .maintain_aspect_ratio(true)
                    .fit_to_exact_size(Vec2::splat(img_sz))
                    .rounding(Rounding::same(4.0))
                    .show_loading_spinner(false),
            );
        }

        // rarity bar under the image
        let bar = Rect::from_min_max(
            pos2(rect.min.x, img_rect.max.y + 2.0),
            pos2(rect.max.x, img_rect.max.y + 5.0),
        );
        painter.rect_filled(bar, Rounding::ZERO, rarity_color(&it.rarity));

        // name
        let name_rect = Rect::from_min_max(
            pos2(rect.min.x + pad, bar.max.y + 3.0),
            pos2(rect.max.x - pad, rect.max.y),
        );
        ui.put(
            name_rect,
            egui::Label::new(RichText::new(short(&it.name, 16)).size(12.0).color(TEXT))
                .selectable(false),
        );

        let date = it.added.as_deref().map(|s| &s[..s.len().min(10)]).unwrap_or("");
        let mut tip = format!("{}  ·  {}", it.name, cap_first(&it.rarity));
        if !it.season.is_empty() {
            tip.push_str(&format!("\n{}", it.season));
        }
        if !date.is_empty() {
            tip.push_str(&format!("  ·  added {date}"));
        }
        resp.on_hover_text(tip);
    }
}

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
        let locker = self.locker.as_ref().unwrap();

        // Distinct seasons present, ordered by Epic's backend season value.
        let season_list: Vec<(i64, String)> = {
            let mut m = std::collections::BTreeMap::new();
            for it in &locker.items {
                if !it.season.is_empty() {
                    m.insert(it.season_num.unwrap_or(i64::MAX), it.season.clone());
                }
            }
            m.into_iter().collect()
        };

        // Header + filters
        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.heading(
                    RichText::new(format!("{}'s Locker", locker.display_name)).color(TEXT),
                );
                ui.label(
                    RichText::new(format!("  {} cosmetics", locker.total.max(locker.items.len())))
                        .color(MUTED),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .hint_text("Search…")
                            .desired_width(220.0),
                    );
                });
            });
            ui.add_space(4.0);

            // type chips
            ui.horizontal_wrapped(|ui| {
                let all = self.type_filter.is_none();
                if ui.selectable_label(all, "All").clicked() {
                    self.type_filter = None;
                }
                for (key, label) in TYPE_ORDER {
                    let count = locker.items.iter().filter(|i| i.typ == *key).count();
                    if count == 0 {
                        continue;
                    }
                    let sel = self.type_filter.as_deref() == Some(*key);
                    if ui
                        .selectable_label(sel, format!("{label} {count}"))
                        .clicked()
                    {
                        self.type_filter = if sel { None } else { Some((*key).to_string()) };
                    }
                }
            });
            ui.add_space(2.0);

            // sort + rarity filters
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Sort").color(MUTED));
                egui::ComboBox::from_id_salt("sort")
                    .selected_text(self.sort.label())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.sort, Sort::Type, "Type");
                        ui.selectable_value(&mut self.sort, Sort::Name, "Name");
                        ui.selectable_value(&mut self.sort, Sort::Rarity, "Rarity");
                        ui.selectable_value(&mut self.sort, Sort::Newest, "Newest");
                        ui.selectable_value(&mut self.sort, Sort::Oldest, "Oldest");
                    });
                ui.separator();
                ui.label(RichText::new("Season").color(MUTED));
                egui::ComboBox::from_id_salt("season")
                    .selected_text(self.season_filter.as_deref().unwrap_or("All"))
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(self.season_filter.is_none(), "All")
                            .clicked()
                        {
                            self.season_filter = None;
                        }
                        for (_, label) in &season_list {
                            let sel = self.season_filter.as_deref() == Some(label.as_str());
                            if ui.selectable_label(sel, label).clicked() {
                                self.season_filter = if sel { None } else { Some(label.clone()) };
                            }
                        }
                    });
                ui.separator();
                ui.label(RichText::new("Rarity").color(MUTED));
                if ui.selectable_label(self.rarity_filter.is_none(), "All").clicked() {
                    self.rarity_filter = None;
                }
                let mut rarities: Vec<&str> = locker
                    .items
                    .iter()
                    .map(|i| i.rarity.as_str())
                    .filter(|r| !r.is_empty())
                    .collect();
                rarities.sort_by_key(|r| (rarity_rank(r), *r));
                rarities.dedup();
                for r in rarities {
                    let sel = self.rarity_filter.as_deref() == Some(r);
                    if ui
                        .selectable_label(sel, RichText::new(cap_first(r)).color(rarity_color(r)))
                        .clicked()
                    {
                        self.rarity_filter = if sel { None } else { Some(r.to_string()) };
                    }
                }
            });
            ui.add_space(6.0);
        });

        // Filtered index list (cheap for a few thousand items)
        let q = self.search.to_lowercase();
        let mut filtered: Vec<usize> = locker
            .items
            .iter()
            .enumerate()
            .filter(|(_, it)| {
                self.type_filter.as_deref().map_or(true, |t| it.typ == t)
                    && self.rarity_filter.as_deref().map_or(true, |r| it.rarity == r)
                    && self.season_filter.as_deref().map_or(true, |s| it.season == s)
                    && (q.is_empty() || it.name.to_lowercase().contains(&q))
            })
            .map(|(i, _)| i)
            .collect();
        match self.sort {
            Sort::Type => {} // file order is already type, then name
            Sort::Name => filtered.sort_by(|&a, &b| {
                locker.items[a]
                    .name
                    .to_lowercase()
                    .cmp(&locker.items[b].name.to_lowercase())
            }),
            Sort::Rarity => filtered.sort_by(|&a, &b| {
                let (ra, rb) = (&locker.items[a], &locker.items[b]);
                rarity_rank(&ra.rarity)
                    .cmp(&rarity_rank(&rb.rarity))
                    .then(ra.name.to_lowercase().cmp(&rb.name.to_lowercase()))
            }),
            Sort::Newest => {
                filtered.sort_by(|&a, &b| locker.items[b].added.cmp(&locker.items[a].added))
            }
            Sort::Oldest => {
                filtered.sort_by(|&a, &b| locker.items[a].added.cmp(&locker.items[b].added))
            }
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            let pad = 10.0;
            let col_w = 118.0;
            let row_h = col_w + 34.0; // image + rarity bar + name
            let avail = ui.available_width();
            let cols = (((avail + pad) / (col_w + pad)).floor() as usize).max(1);
            let rows = filtered.len().div_ceil(cols);

            if filtered.is_empty() {
                ui.add_space(30.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No cosmetics match your filters.").color(MUTED));
                });
                return;
            }

            ui.spacing_mut().item_spacing = vec2(pad, pad);
            egui::ScrollArea::vertical()
                .auto_shrink([false; 2])
                .show_rows(ui, row_h, rows, |ui, range| {
                    for r in range {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = pad;
                            for c in 0..cols {
                                let k = r * cols + c;
                                if k >= filtered.len() {
                                    break;
                                }
                                let it = &locker.items[filtered[k]];
                                self.draw_card(ui, it, col_w, row_h);
                            }
                        });
                    }
                });
        });
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 820.0])
            .with_min_inner_size([520.0, 400.0])
            .with_title("FN Locker Display"),
        ..Default::default()
    };
    eframe::run_native(
        "FN Locker Display",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
