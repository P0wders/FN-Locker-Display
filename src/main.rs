// FN Locker Display — browse your Fortnite locker (egui), styled after
// Fortnite Porting: app sidebar · categories · tile grid · details panel.
// Only on-screen tiles request their images, so 2000+ items stay smooth.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// The binary is named FNLockerDisplay (see Cargo.toml), not snake_case.
#![allow(non_snake_case)]

mod async_image;
mod data;
mod export;
mod rarity_art;
mod theme;
mod views;
mod widgets;
mod window_style;

use data::{load_locker, Filters, Index, Locker};
use eframe::egui;
use theme::*;
use views::{State, View};
use widgets::*;

/// mimalloc hands freed memory back to Windows promptly (the default
/// allocator tends to keep it), so RAM actually drops after a big export.
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Optional self-screenshot (FNLD_SHOT=path.png) used to produce previews.
pub struct Shot {
    path: String,
    delay: f64,
    requested: bool,
}

impl Shot {
    fn from_env(path_var: &str, delay_var: &str) -> Option<Self> {
        std::env::var(path_var).ok().map(|path| Shot {
            path,
            delay: std::env::var(delay_var).ok().and_then(|s| s.parse().ok()).unwrap_or(10.0),
            requested: false,
        })
    }
}

/// Self-screenshot of the window `ctx` belongs to (used to make previews).
pub fn run_shot(ctx: &egui::Context, slot: &mut Option<Shot>, close_when_done: bool) {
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

struct App {
    data: Option<(Locker, Index)>,
    error: Option<String>,
    st: State,
    shot: Option<Shot>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        // Added last, so egui tries it first: decodes icons off the UI thread.
        cc.egui_ctx.add_image_loader(std::sync::Arc::new(async_image::AsyncImageLoader::new()));
        install_fonts(&cc.egui_ctx);
        window_style::round_corners(cc);

        // Settings first: they say which locker file to read.
        let settings = data::Settings::load();
        let (data, error) = match load_locker(&settings.locker_path()) {
            Ok(l) => {
                let ix = Index::build(&l);
                (Some((l, ix)), None)
            }
            Err(e) => (None, Some(e)),
        };

        // Optional start state (handy for previews/screenshots).
        let view = match std::env::var("FNLD_VIEW").as_deref() {
            Ok("locker") => View::Locker,
            Ok("list") => View::List,
            Ok("seasons") => View::Seasons,
            Ok("settings") => View::Settings,
            _ => View::Home,
        };
        let f = Filters {
            typ: std::env::var("FNLD_TAB").ok(),
            ..Default::default()
        };
        let selected = std::env::var("FNLD_SELECT")
            .ok()
            .and_then(|n| data.as_ref().and_then(|(l, _)| l.items.iter().position(|i| i.name == n)));
        let export = export::ExportUi::new(
            std::env::var("FNLD_EXPORT_OPEN").is_ok() || std::env::var("FNLD_EXPORT_PREVIEW").is_ok(),
            Shot::from_env("FNLD_SHOT_EXPORT", "FNLD_SHOT_EXPORT_DELAY"),
        );
        let st = State::new(view, f, selected, export, settings);
        install_visuals(&cc.egui_ctx);

        Self { data, error, st, shot: Shot::from_env("FNLD_SHOT", "FNLD_SHOT_DELAY") }
    }

    fn reload(&mut self) {
        match load_locker(&self.st.settings.locker_path()) {
            Ok(l) => {
                let ix = Index::build(&l);
                self.data = Some((l, ix));
                self.error = None;
            }
            Err(e) => self.error = Some(e),
        }
        self.st.reset_for_reload();
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        run_shot(ctx, &mut self.shot, true);
        self.st.poll_locker_pick();
        if std::mem::take(&mut self.st.reload) {
            self.reload();
        }
        let mut close = false;
        let Some((l, ix)) = &self.data else {
            close |= title_bar(ctx, "main", |ui| {
                logo(ui, 18.0);
                label(ui, "FN Locker Display", semibold(13.0), TEXT);
            });
            let err = self.error.clone().unwrap_or_default();
            egui::CentralPanel::default().frame(egui::Frame::none().fill(WIN)).show(ctx, |ui| {
                ui.add_space(80.0);
                ui.vertical_centered(|ui| {
                    label(ui, I_EMPTY, regular(34.0), TEXT3);
                    ui.add_space(6.0);
                    label(ui, "Couldn't load the locker", semibold(18.0), TEXT);
                    ui.add_space(8.0);
                    label(ui, err, regular(13.5), TEXT2);
                    ui.add_space(14.0);
                    let picking = self.st.picking_locker();
                    let st = &mut self.st;
                    let custom = st.settings.locker_source == data::LockerSource::Custom && data::locker_path_arg().is_none();
                    let n = if custom { 3.0 } else { 2.0 };
                    ui.allocate_ui_with_layout(egui::vec2(n * 150.0, 36.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if Btn::text(I_FOLDER, if picking { "Choosing…" } else { "Choose file…" })
                            .accent()
                            .enabled(!picking)
                            .show(ui)
                            .on_hover_text("Pick your locker JSON in the file explorer")
                            .clicked()
                        {
                            st.pick_locker_file(ctx);
                        }
                        if custom && Btn::new(None, Some("Use cosmetics.json")).show(ui).clicked() {
                            st.settings.locker_source = data::LockerSource::Default;
                            st.reload = true;
                        }
                        if Btn::text(I_REFRESH, "Try again").show(ui).clicked() {
                            st.reload = true;
                        }
                    });
                });
            });
            self.st.persist(ctx);
            if close {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            return;
        };
        let st = &mut self.st;
        st.shortcuts(ctx);
        sweep_icons(ctx);

        // Preview switch: show only the export window's contents (used to
        // screenshot it where a second native window can't be opened).
        if std::env::var("FNLD_EXPORT_SCREEN").is_ok() {
            let list = st.list(l);
            let f = st.f.clone();
            st.export.open = true;
            st.export.show(ctx, l, &mut st.settings, &f, &list);
            return;
        }

        close |= title_bar(ctx, "main", |ui| {
            logo(ui, 18.0);
            label(ui, "FN Locker", semibold(13.0), TEXT);
            ui.add_space(-4.0);
            label(ui, "Display", semibold(13.0), accent_light());
            label(ui, format!("v{}", env!("CARGO_PKG_VERSION")), regular(12.5), TEXT3);
        });
        resize_grip(ctx, "main");
        st.app_sidebar(ctx, l, ix);

        let list = st.list(l);
        let f = st.f.clone();
        st.export.show(ctx, l, &mut st.settings, &f, &list);
        st.content(ctx, l, ix);
        st.persist(ctx);
        if close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if let Some(code) = export::cli_export(&args) {
        std::process::exit(code);
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([std::env::var("FNLD_W").ok().and_then(|v| v.parse().ok()).unwrap_or(1600.0), std::env::var("FNLD_H").ok().and_then(|v| v.parse().ok()).unwrap_or(900.0)])
            .with_min_inner_size([1100.0, 640.0])
            .with_decorations(false)
            .with_resizable(true)
            .with_title("FN Locker Display")
            .with_icon(std::sync::Arc::new(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default(),
            )),
        ..Default::default()
    };
    eframe::run_native("FN Locker Display", options, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}
