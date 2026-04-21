mod actions;
mod app_state;
mod history_view;
mod input;
mod painter;
mod search_bar;
mod search_view;
mod single_instance;
mod tabs;

use app_state::{ActionState, DataCache, HistoryState, SearchState, SyncState, ViewTab};
use painter::{c32, draw_running, draw_search_bg};

use chrono::{Local, NaiveDate};
use eframe::egui;
use egui::{Color32, CornerRadius, Rect, Stroke, StrokeKind, pos2, vec2};
use harvester::credentials;
use harvester::fuzzy;
use harvester::palette::{self, Palette};
use harvester::service::{self, HarvestService};
use harvester::user_config;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub(crate) const WIN_W: f32 = 620.0;
pub(crate) const PAD: f32 = 16.0;
pub(crate) const GAP: f32 = 12.0;
pub(crate) const SEARCH_H: f32 = 52.0;
pub(crate) const ROW_H: f32 = 44.0;
pub(crate) const RUNNING_H: f32 = 44.0;
pub(crate) const MAX_VISIBLE: usize = 7;
pub(crate) const TAB_BAR_H: f32 = 28.0;
pub(crate) const HISTORY_ROW_H: f32 = 32.0;
pub(crate) const HISTORY_DAY_HEADER_H: f32 = 24.0;
pub(crate) const HISTORY_AREA_H: f32 = 380.0;
pub(crate) const EAGER_DAYS: i64 = 7;
pub(crate) const LOAD_MORE_DAYS: i64 = 7;

fn main() -> eframe::Result {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("harvester=info"))
        .init();

    if single_instance::signal_existing() {
        log::info!("Existing harvester instance found; sent SIGTERM and exiting");
        return Ok(());
    }
    let _lock = single_instance::lock();
    log::info!("Starting harvester GUI");

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_inner_size([WIN_W, 600.0])
            .with_resizable(false),
        ..Default::default()
    };
    eframe::run_native(
        "harvester",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}

pub(crate) struct App {
    service: Option<HarvestService>,
    pub(crate) pal: Palette,
    pub(crate) cache: DataCache,
    pub(crate) search: SearchState,
    sync: SyncState,
    pub(crate) action: ActionState,
    pub(crate) date: NaiveDate,
    pub(crate) first: bool,
    needs_center: bool,
    pub(crate) tab: ViewTab,
    pub(crate) history: HistoryState,
    last_sent_height: f32,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "inter".into(),
            Arc::new(egui::FontData::from_static(include_bytes!(
                "../../../assets/Inter-Regular.ttf"
            ))),
        );
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .insert(0, "inter".into());
        cc.egui_ctx.set_fonts(fonts);

        egui_extras::install_image_loaders(&cc.egui_ctx);

        let mut vis = egui::Visuals::dark();
        vis.panel_fill = Color32::TRANSPARENT;
        vis.window_fill = Color32::TRANSPARENT;
        cc.egui_ctx.set_visuals(vis);

        let theme = match user_config::load_theme_settings() {
            Ok(theme) => theme,
            Err(err) => {
                log::warn!("Failed to load user theme config: {err}. Using defaults.");
                user_config::ThemeSettings::default()
            }
        };
        let pal = palette::generate_with_accent(
            theme.foreground,
            theme.background,
            theme.opacity,
            theme.accent,
        );
        let date = Local::now().date_naive();
        let service = credentials::load_config()
            .ok()
            .zip(service::open_db())
            .map(|(config, db)| HarvestService::new(config, db));

        let mut app = Self {
            service,
            pal,
            cache: DataCache::default(),
            search: SearchState::default(),
            sync: SyncState {
                last_sync: Instant::now(),
                rx: None,
            },
            action: ActionState::default(),
            date,
            first: true,
            needs_center: true,
            tab: ViewTab::default(),
            history: HistoryState::default(),
            last_sent_height: 0.0,
        };
        app.reload();
        app.spawn_sync(true);
        app
    }

    pub(crate) fn reload(&mut self) {
        if let Some(svc) = &self.service {
            match svc.reload() {
                Ok((combos, running)) => {
                    self.cache.combos = combos;
                    self.cache.running = running;
                }
                Err(e) => log::error!("reload failed: {e}"),
            }

            let span_days = self.cache.history_total_days_loaded.max(1);
            let from = self.date - chrono::Duration::days(span_days - 1);
            match svc.history_entries(from, self.date) {
                Ok(history) => self.cache.history = history,
                Err(e) => log::error!("history reload failed: {e}"),
            }
        }
        self.rebuild_history_layout();
        self.history.history_exhausted = false;
        self.rerank();
    }

    pub(crate) fn rebuild_history_layout(&mut self) {
        let (flat, entries, content_h) = history_view::build_flat_rows(&self.cache.history);
        self.history.flat = flat;
        self.history.entry_count = entries;
        self.history.content_h = content_h;
        self.refresh_sel_row_y();
    }

    pub(crate) fn refresh_sel_row_y(&mut self) {
        self.history.sel_row_y = history_view::nth_entry(&self.history.flat, self.history.sel)
            .map(|(_, y, h)| (y, h));
    }

    fn spawn_sync(&mut self, full: bool) {
        if self.sync.rx.is_some() {
            return; // sync already in flight
        }
        let Some(svc) = &self.service else {
            return;
        };
        let cfg = svc.config.clone();
        let date = self.date;
        let (tx, rx) = std::sync::mpsc::channel();
        self.sync.rx = Some(rx);
        std::thread::spawn(move || {
            if let Some(db) = service::open_db() {
                let svc = HarvestService::new(cfg, db);
                if full {
                    let ago = (Local::now() - chrono::Duration::days(30)).date_naive();
                    let _ = svc.sync_full(ago, date);
                } else {
                    let _ = svc.sync_today(date);
                }
            }
            let _ = tx.send(());
        });
    }

    pub(crate) fn rerank(&mut self) {
        self.search.filtered =
            fuzzy::rank_combos(&self.cache.combos, &self.search.query, MAX_VISIBLE);
        if self.search.filtered.is_empty() {
            self.search.sel = 0;
        } else if self.search.sel >= self.search.filtered.len() {
            self.search.sel = self.search.filtered.len() - 1;
        }
    }

    fn update_elapsed(&mut self) {
        self.cache.elapsed = harvester::format::format_elapsed(
            self.cache.running.as_ref().and_then(|e| e.timer_started_at),
        );
    }

    fn height(&self) -> f32 {
        let mut h = PAD * 2.0;
        if self.cache.running.is_some() {
            h += RUNNING_H + GAP;
        }
        h += SEARCH_H + GAP;
        match self.tab {
            ViewTab::Search => {
                let n = self.search.filtered.len().min(MAX_VISIBLE);
                if n > 0 {
                    h += n as f32 * ROW_H + 12.0 + GAP;
                }
            }
            ViewTab::History => {
                h += HISTORY_AREA_H + GAP;
            }
        }
        h += TAB_BAR_H + GAP;
        h.clamp(140.0, 1200.0)
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.update_elapsed();

        if self.needs_center
            && let Some(cmd) = egui::ViewportCommand::center_on_screen(&ctx)
        {
            ctx.send_viewport_cmd(cmd);
            self.needs_center = false;
        }

        if let Some(rx) = &self.sync.rx
            && rx.try_recv().is_ok()
        {
            self.sync.rx = None;
            self.reload();
            self.sync.last_sync = Instant::now();
        }

        if let Some(rx) = &self.action.rx
            && let Ok(outcome) = rx.try_recv()
        {
            self.action.rx = None;
            self.action.label = None;
            let close_on_success = self.action.close_on_success;
            self.action.close_on_success = false;
            match outcome {
                Ok(()) => {
                    self.reload();
                    self.spawn_sync(false);
                    if close_on_success {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                Err(msg) => {
                    log::error!("{msg}");
                    self.action.error = Some(msg);
                    self.reload();
                }
            }
        }

        if self.sync.last_sync.elapsed() > Duration::from_secs(60) {
            self.spawn_sync(false);
        }

        input::handle(self, &ctx);

        // Smooth selection animation (Search-tab only; History manages its own).
        let target = self.search.sel as f32 * ROW_H;
        self.search.sel_y += (target - self.search.sel_y) * 0.3;

        let time = ctx.input(|i| i.time);
        let pal = self.pal;

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show_inside(ui, |ui| {
                let screen = ctx.input(|i| i.viewport_rect());
                let content = screen.shrink(PAD);
                let mut cy = content.min.y;
                let cw = content.width();
                let cx = content.min.x;

                // Phase 1: paint backgrounds (immutable borrow of ui)
                {
                    let p = ui.painter();
                    p.rect_filled(screen, CornerRadius::same(14), c32(pal.bg_base));
                    p.rect_stroke(
                        screen,
                        CornerRadius::same(14),
                        Stroke::new(1.0, c32(pal.border)),
                        StrokeKind::Outside,
                    );
                    if let Some(entry) = self.cache.running.clone() {
                        let r = Rect::from_min_size(pos2(cx, cy), vec2(cw, RUNNING_H));
                        draw_running(p, &pal, &r, &entry, &self.cache.elapsed, time);
                    }
                    let sr = Rect::from_min_size(
                        pos2(
                            cx,
                            cy + if self.cache.running.is_some() {
                                RUNNING_H + GAP
                            } else {
                                0.0
                            },
                        ),
                        vec2(cw, SEARCH_H),
                    );
                    draw_search_bg(p, &pal, &sr, time);
                }

                if self.cache.running.is_some() {
                    cy += RUNNING_H + GAP;
                }

                // Phase 2: interactive search/note bar (see search_bar module).
                search_bar::draw(self, ui, cx, cy, cw, time);
                cy += SEARCH_H + GAP;

                // Phase 3: per-tab body.
                match self.tab {
                    ViewTab::Search => search_view::render(self, ui, cx, cy, cw),
                    ViewTab::History => history_view::render(self, ui, cx, cy, cw),
                }

                // Phase 4: bottom tab bar.
                let tab_rect = Rect::from_min_size(
                    pos2(cx, content.max.y - TAB_BAR_H),
                    vec2(cw, TAB_BAR_H),
                );
                if let Some(clicked) = tabs::draw(
                    ui,
                    &pal,
                    tab_rect,
                    self.tab,
                    self.cache.history.len(),
                ) && clicked != self.tab
                {
                    self.tab = clicked;
                    self.action.error = None;
                }
            });

        let h = self.height();
        if (h - self.last_sent_height).abs() > 0.5 {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(WIN_W, h)));
            self.last_sent_height = h;
        }
        ctx.request_repaint_after(Duration::from_millis(50));
    }
}
