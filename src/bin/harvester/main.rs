mod app_state;
mod painter;

use app_state::{ActionResult, ActionState, DataCache, SearchState, SyncState};
use painter::{c32, draw_glow, draw_row, draw_running, draw_search_bg, draw_today};

use chrono::{Local, NaiveDate};
use eframe::egui;
use egui::{Color32, CornerRadius, FontId, Rect, RichText, Stroke, StrokeKind, pos2, vec2};
use harvester::credentials;
use harvester::fuzzy;
use harvester::palette::{self, Palette};
use harvester::service::{self, HarvestService};
use harvester::user_config;
use std::sync::Arc;
use std::time::{Duration, Instant};

const WIN_W: f32 = 620.0;
const PAD: f32 = 16.0;
const GAP: f32 = 12.0;
const SEARCH_H: f32 = 52.0;
const ROW_H: f32 = 44.0;
const RUNNING_H: f32 = 44.0;
pub(crate) const TODAY_ROW_H: f32 = 30.0;
const MAX_VISIBLE: usize = 7;

fn main() -> eframe::Result {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("harvester=info"))
        .init();
    log::info!("Starting harvester GUI");

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_inner_size([WIN_W, 400.0])
            .with_resizable(false),
        ..Default::default()
    };
    eframe::run_native(
        "harvester",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}

struct App {
    service: Option<HarvestService>,
    pal: Palette,
    cache: DataCache,
    search: SearchState,
    sync: SyncState,
    action: ActionState,
    date: NaiveDate,
    first: bool,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        // Load Inter font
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

        // Transparent dark visuals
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
        };
        app.reload();
        app.spawn_sync(true);
        app
    }

    fn reload(&mut self) {
        if let Some(svc) = &self.service {
            if let Ok((combos, today, running)) = svc.reload(self.date) {
                self.cache.combos = combos;
                self.cache.today = today;
                self.cache.running = running;
            }
        }
        self.rerank();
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

    fn rerank(&mut self) {
        self.search.filtered =
            fuzzy::rank_combos(&self.cache.combos, &self.search.query, MAX_VISIBLE);
        if self.search.filtered.is_empty() {
            self.search.sel = 0;
        } else if self.search.sel >= self.search.filtered.len() {
            self.search.sel = self.search.filtered.len() - 1;
        }
    }

    fn start_timer(&mut self, close_on_success: bool) {
        if self.action.is_busy() {
            return;
        }
        if self.search.filtered.is_empty() || self.search.sel >= self.search.filtered.len() {
            return;
        }
        let combo = &self.cache.combos[self.search.filtered[self.search.sel].index];
        let (pid, tid) = (combo.project_id, combo.task_id);
        let Some(svc) = &self.service else {
            return;
        };
        let cfg = svc.config.clone();
        let date = self.date;
        let (tx, rx) = std::sync::mpsc::channel();
        self.action.rx = Some(rx);
        self.action.label = Some("Starting...");
        self.action.close_on_success = close_on_success;
        self.action.error = None;
        // Clear the query immediately so the UI feels responsive while the
        // network call runs; the result handler will reload data on completion.
        self.search.query.clear();
        self.rerank();
        std::thread::spawn(move || {
            let result = match service::open_db() {
                Some(db) => {
                    let svc = HarvestService::new(cfg, db);
                    svc.start_timer(pid, tid, date, "")
                        .map(|_| ())
                        .map_err(|e| format!("Failed to start timer: {e}"))
                }
                None => Err("Failed to open database".to_string()),
            };
            let _ = tx.send(ActionResult::StartTimer(result));
        });
    }

    fn stop_timer(&mut self) {
        if self.action.is_busy() {
            return;
        }
        let id = match &self.cache.running {
            Some(e) => e.id,
            None => return,
        };
        let Some(svc) = &self.service else {
            return;
        };
        let cfg = svc.config.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.action.rx = Some(rx);
        self.action.label = Some("Stopping...");
        self.action.close_on_success = false;
        self.action.error = None;
        std::thread::spawn(move || {
            let result = match service::open_db() {
                Some(db) => {
                    let svc = HarvestService::new(cfg, db);
                    svc.stop_timer(id)
                        .map_err(|e| format!("Failed to stop timer: {e}"))
                }
                None => Err("Failed to open database".to_string()),
            };
            let _ = tx.send(ActionResult::StopTimer(result));
        });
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
        let n = self.search.filtered.len().min(MAX_VISIBLE);
        if n > 0 {
            h += n as f32 * ROW_H + 12.0 + GAP;
        }
        if !self.cache.today.is_empty() {
            h += 1.0 + 10.0 + 22.0 + self.cache.today.len() as f32 * TODAY_ROW_H;
        }
        h.clamp(140.0, 780.0)
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn ui(&mut self, _ui: &mut egui::Ui, _frame: &mut eframe::Frame) {}

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.update_elapsed();

        // Check if background sync finished
        if let Some(rx) = &self.sync.rx
            && rx.try_recv().is_ok()
        {
            self.sync.rx = None;
            self.reload();
            self.sync.last_sync = Instant::now();
        }

        // Check if a background HTTP action (start/stop timer) finished.
        if let Some(rx) = &self.action.rx
            && let Ok(result) = rx.try_recv()
        {
            self.action.rx = None;
            self.action.label = None;
            let close_on_success = self.action.close_on_success;
            self.action.close_on_success = false;
            let outcome = match result {
                ActionResult::StartTimer(r) | ActionResult::StopTimer(r) => r,
            };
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
                    // Reload anyway: a partial-success may have updated DB state.
                    self.reload();
                }
            }
        }

        // Re-sync today's entries every 60 seconds (non-blocking)
        if self.sync.last_sync.elapsed() > Duration::from_secs(60) {
            self.spawn_sync(false);
        }

        // Consume nav keys before widgets see them
        let enter = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        let shift_enter =
            ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::Enter));
        let tab = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab));
        let esc = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let up = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp));
        let down = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown));

        if esc {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if up && !self.search.filtered.is_empty() {
            self.search.sel = if self.search.sel == 0 {
                self.search.filtered.len() - 1
            } else {
                self.search.sel - 1
            };
        }
        if down && !self.search.filtered.is_empty() {
            self.search.sel = (self.search.sel + 1) % self.search.filtered.len();
        }
        if shift_enter {
            // Window will close once the worker completes successfully.
            self.start_timer(true);
        } else if enter {
            self.start_timer(false);
        }
        if tab {
            self.stop_timer();
        }

        // Smooth selection animation
        let target = self.search.sel as f32 * ROW_H;
        self.search.sel_y += (target - self.search.sel_y) * 0.3;

        let time = ctx.input(|i| i.time);
        let pal = self.pal;

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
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

                // Phase 2: TextEdit widget (mutable borrow of ui)
                let te_rect = Rect::from_min_size(
                    pos2(cx + 18.0, cy + (SEARCH_H - 26.0) / 2.0),
                    vec2(cw - 36.0, 26.0),
                );
                let resp = ui.put(
                    te_rect,
                    egui::TextEdit::singleline(&mut self.search.query)
                        .font(FontId::proportional(22.0))
                        .text_color(c32(pal.fg_primary))
                        .desired_width(f32::INFINITY)
                        .frame(egui::Frame::NONE)
                        .hint_text(
                            RichText::new("Search projects...")
                                .color(c32(pal.fg_dim))
                                .size(22.0),
                        ),
                );
                if resp.changed() {
                    self.rerank();
                }
                if self.first {
                    resp.request_focus();
                    self.first = false;
                }
                if !resp.has_focus() {
                    resp.request_focus();
                }

                // Busy/error indicator inside the right edge of the search bar.
                if let Some(label) = self.action.label {
                    // Animated dots so the user can see we're alive.
                    let dots = match ((time * 2.0) as i64).rem_euclid(4) {
                        0 => "",
                        1 => ".",
                        2 => "..",
                        _ => "...",
                    };
                    let p = ui.painter();
                    p.text(
                        pos2(cx + cw - 18.0, cy + SEARCH_H / 2.0),
                        egui::Align2::RIGHT_CENTER,
                        format!("{label}{dots}"),
                        FontId::proportional(13.0),
                        c32(pal.fg_dim),
                    );
                } else if let Some(err) = self.action.error.as_deref() {
                    let p = ui.painter();
                    p.text(
                        pos2(cx + cw - 18.0, cy + SEARCH_H / 2.0),
                        egui::Align2::RIGHT_CENTER,
                        err,
                        FontId::proportional(12.0),
                        c32(pal.error_color),
                    );
                }
                cy += SEARCH_H + GAP;

                // Phase 3: paint results + today (immutable borrow again)
                let p = ui.painter();
                let n = self.search.filtered.len().min(MAX_VISIBLE);
                if n > 0 {
                    let rh = n as f32 * ROW_H + 12.0;
                    let rr = Rect::from_min_size(pos2(cx, cy), vec2(cw, rh));
                    p.rect_filled(rr, CornerRadius::same(12), c32(pal.bg_surface));

                    let sel_rect = Rect::from_min_size(
                        pos2(rr.left() + 4.0, rr.top() + 6.0 + self.search.sel_y),
                        vec2(rr.width() - 8.0, ROW_H),
                    );
                    draw_glow(p, &sel_rect, c32(pal.accent), 0.25);
                    p.rect_filled(sel_rect, CornerRadius::same(10), c32(pal.bg_selected));

                    let bar = Rect::from_min_size(
                        pos2(sel_rect.left() + 3.0, sel_rect.center().y - 14.0),
                        vec2(3.0, 28.0),
                    );
                    p.rect_filled(bar, CornerRadius::same(2), c32(pal.accent));

                    for (i, ranked) in self.search.filtered.iter().take(n).enumerate() {
                        let combo = &self.cache.combos[ranked.index];
                        let row_rect = Rect::from_min_size(
                            pos2(rr.left() + 4.0, rr.top() + 6.0 + i as f32 * ROW_H),
                            vec2(rr.width() - 8.0, ROW_H),
                        );
                        draw_row(p, &pal, &row_rect, combo, i, i == self.search.sel);
                    }
                    cy += rh + GAP;
                }

                if !self.cache.today.is_empty() {
                    draw_today(p, &pal, pos2(cx, cy), cw, &self.cache.today);
                }
            });

        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(WIN_W, self.height())));
        ctx.request_repaint_after(Duration::from_millis(50));
    }
}
