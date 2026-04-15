use chrono::Local;
use eframe::egui;
use egui::{Color32, CornerRadius, FontId, Pos2, Rect, RichText, Stroke, StrokeKind, pos2, vec2};
use harvester::api::HarvestClient;
use harvester::credentials;
use harvester::db::Db;
use harvester::fuzzy::{self, RankedResult};
use harvester::models::{RankedCombo, TimeEntry};
use harvester::palette::{self, Color, Palette};
use harvester::user_config;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

const WIN_W: f32 = 620.0;
const PAD: f32 = 16.0;
const GAP: f32 = 12.0;
const SEARCH_H: f32 = 52.0;
const ROW_H: f32 = 44.0;
const RUNNING_H: f32 = 44.0;
const TODAY_ROW_H: f32 = 30.0;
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
    db: Option<Db>,
    api: Option<HarvestClient>,
    config: Option<harvester::models::Config>,
    pal: Palette,
    combos: Vec<RankedCombo>,
    filtered: Vec<RankedResult>,
    today: Vec<TimeEntry>,
    running: Option<TimeEntry>,
    search: String,
    sel: usize,
    date: String,
    elapsed: String,
    sel_y: f32,
    first: bool,
    last_sync: Instant,
    sync_rx: Option<mpsc::Receiver<()>>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        // Load Inter font
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "inter".into(),
            Arc::new(egui::FontData::from_static(include_bytes!(
                "../../assets/Inter-Regular.ttf"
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
        let date = Local::now().format("%Y-%m-%d").to_string();
        let config = credentials::load_config().ok();
        let db = open_db();
        let api = config.as_ref().map(HarvestClient::new);

        let mut app = Self {
            db,
            api,
            config,
            pal,
            combos: vec![],
            filtered: vec![],
            today: vec![],
            running: None,
            search: String::new(),
            sel: 0,
            date,
            elapsed: "00:00:00".into(),
            sel_y: 0.0,
            first: true,
            last_sync: Instant::now(),
            sync_rx: None,
        };
        // Load cached data from DB immediately — window appears fast
        app.reload();
        // Sync from Harvest API in background
        app.spawn_sync(true);
        app
    }

    fn reload(&mut self) {
        if let Some(db) = &self.db {
            self.combos = db.get_all_combos().unwrap_or_default();
            self.today = db.get_today_entries(&self.date).unwrap_or_default();
            self.running = db.get_running_entry().unwrap_or(None);
        }
        self.rerank();
    }

    fn spawn_sync(&mut self, full: bool) {
        if self.sync_rx.is_some() {
            return; // sync already in flight
        }
        let Some(cfg) = self.config.clone() else {
            return;
        };
        let date = self.date.clone();
        let (tx, rx) = mpsc::channel();
        self.sync_rx = Some(rx);
        std::thread::spawn(move || {
            let client = HarvestClient::new(&cfg);
            if let Some(db) = open_db() {
                let _ = db.clear_running_flags();
                if full {
                    let _ = client.sync_project_assignments(&db);
                    let ago = (Local::now() - chrono::Duration::days(30))
                        .format("%Y-%m-%d")
                        .to_string();
                    let _ = client.sync_time_entries(&db, &ago, &date);
                } else {
                    let _ = client.sync_time_entries(&db, &date, &date);
                }
            }
            let _ = tx.send(());
        });
    }

    fn rerank(&mut self) {
        self.filtered = fuzzy::rank_combos(&self.combos, &self.search, MAX_VISIBLE);
        if self.filtered.is_empty() {
            self.sel = 0;
        } else if self.sel >= self.filtered.len() {
            self.sel = self.filtered.len() - 1;
        }
    }

    fn start_timer(&mut self) {
        if self.filtered.is_empty() || self.sel >= self.filtered.len() {
            return;
        }
        let combo = &self.combos[self.filtered[self.sel].index];
        let (pid, tid) = (combo.project_id, combo.task_id);
        log::info!("Starting: {} > {}", combo.project_code, combo.task_name);
        let now = Local::now().format("%H:%M").to_string();
        if let (Some(c), Some(d)) = (&self.api, &self.db) {
            match c.create_time_entry(pid, tid, &self.date, Some(&now), "") {
                Ok(entry) => {
                    log::info!("Started (id={})", entry.id);
                    let _ = d.clear_running_flags();
                    let _ = d.upsert_time_entry(&entry);
                }
                Err(e) => log::error!("Failed: {e}"),
            }
        }
        self.search.clear();
        self.reload();
        self.spawn_sync(false);
    }

    fn stop_timer(&mut self) {
        let id = match &self.running {
            Some(e) => e.id,
            None => return,
        };
        log::info!("Stopping timer {id}");
        if let Some(c) = &self.api
            && let Err(e) = c.stop_time_entry(id)
        {
            log::error!("Stop failed: {e}");
        }
        if let Some(d) = &self.db {
            let _ = d.clear_running_flags();
        }
        self.reload();
        self.spawn_sync(false);
    }

    fn update_elapsed(&mut self) {
        if let Some(entry) = &self.running
            && let Some(ts) = &entry.timer_started_at
            && let Ok(started) = chrono::DateTime::parse_from_rfc3339(ts)
        {
            let secs = Local::now()
                .signed_duration_since(started)
                .num_seconds()
                .max(0);
            self.elapsed = format!(
                "{:02}:{:02}:{:02}",
                secs / 3600,
                (secs % 3600) / 60,
                secs % 60
            );
            return;
        }
        self.elapsed = "00:00:00".into();
    }

    fn height(&self) -> f32 {
        let mut h = PAD * 2.0;
        if self.running.is_some() {
            h += RUNNING_H + GAP;
        }
        h += SEARCH_H + GAP;
        let n = self.filtered.len().min(MAX_VISIBLE);
        if n > 0 {
            h += n as f32 * ROW_H + 12.0 + GAP;
        }
        if !self.today.is_empty() {
            h += 1.0 + 10.0 + 22.0 + self.today.len() as f32 * TODAY_ROW_H;
        }
        h.clamp(140.0, 780.0)
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.update_elapsed();

        // Check if background sync finished
        if let Some(rx) = &self.sync_rx
            && rx.try_recv().is_ok()
        {
            self.sync_rx = None;
            self.reload();
            self.last_sync = Instant::now();
        }

        // Re-sync today's entries every 60 seconds (non-blocking)
        if self.last_sync.elapsed() > Duration::from_secs(60) {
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
        if up && !self.filtered.is_empty() {
            self.sel = if self.sel == 0 {
                self.filtered.len() - 1
            } else {
                self.sel - 1
            };
        }
        if down && !self.filtered.is_empty() {
            self.sel = (self.sel + 1) % self.filtered.len();
        }
        if shift_enter {
            self.start_timer();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if enter {
            self.start_timer();
        }
        if tab {
            self.stop_timer();
        }

        // Smooth selection animation
        let target = self.sel as f32 * ROW_H;
        self.sel_y += (target - self.sel_y) * 0.3;

        let time = ctx.input(|i| i.time);
        let pal = self.pal;

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let screen = ctx.screen_rect();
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
                    if let Some(entry) = self.running.clone() {
                        let r = Rect::from_min_size(pos2(cx, cy), vec2(cw, RUNNING_H));
                        draw_running(p, &pal, &r, &entry, &self.elapsed, time);
                    }
                    let sr = Rect::from_min_size(
                        pos2(
                            cx,
                            cy + if self.running.is_some() {
                                RUNNING_H + GAP
                            } else {
                                0.0
                            },
                        ),
                        vec2(cw, SEARCH_H),
                    );
                    draw_search_bg(p, &pal, &sr, time);
                }

                if self.running.is_some() {
                    cy += RUNNING_H + GAP;
                }

                // Phase 2: TextEdit widget (mutable borrow of ui)
                let te_rect = Rect::from_min_size(
                    pos2(cx + 18.0, cy + (SEARCH_H - 26.0) / 2.0),
                    vec2(cw - 36.0, 26.0),
                );
                let resp = ui.put(
                    te_rect,
                    egui::TextEdit::singleline(&mut self.search)
                        .font(FontId::proportional(22.0))
                        .text_color(c32(pal.fg_primary))
                        .desired_width(f32::INFINITY)
                        .frame(false)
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
                cy += SEARCH_H + GAP;

                // Phase 3: paint results + today (immutable borrow again)
                let p = ui.painter();
                let n = self.filtered.len().min(MAX_VISIBLE);
                if n > 0 {
                    let rh = n as f32 * ROW_H + 12.0;
                    let rr = Rect::from_min_size(pos2(cx, cy), vec2(cw, rh));
                    p.rect_filled(rr, CornerRadius::same(12), c32(pal.bg_surface));

                    let sel_rect = Rect::from_min_size(
                        pos2(rr.left() + 4.0, rr.top() + 6.0 + self.sel_y),
                        vec2(rr.width() - 8.0, ROW_H),
                    );
                    draw_glow(p, &sel_rect, c32(pal.accent), 0.25);
                    p.rect_filled(sel_rect, CornerRadius::same(10), c32(pal.bg_selected));

                    let bar = Rect::from_min_size(
                        pos2(sel_rect.left() + 3.0, sel_rect.center().y - 14.0),
                        vec2(3.0, 28.0),
                    );
                    p.rect_filled(bar, CornerRadius::same(2), c32(pal.accent));

                    for (i, ranked) in self.filtered.iter().take(n).enumerate() {
                        let combo = &self.combos[ranked.index];
                        let row_rect = Rect::from_min_size(
                            pos2(rr.left() + 4.0, rr.top() + 6.0 + i as f32 * ROW_H),
                            vec2(rr.width() - 8.0, ROW_H),
                        );
                        draw_row(p, &pal, &row_rect, combo, i, i == self.sel);
                    }
                    cy += rh + GAP;
                }

                if !self.today.is_empty() {
                    draw_today(p, &pal, pos2(cx, cy), cw, &self.today);
                }
            });

        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(WIN_W, self.height())));
        ctx.request_repaint_after(Duration::from_millis(50));
    }
}

// --- Drawing ---

fn draw_running(p: &egui::Painter, pal: &Palette, r: &Rect, e: &TimeEntry, elapsed: &str, t: f64) {
    // Background + border
    p.rect_filled(*r, CornerRadius::same(12), c32(pal.success_dim));
    p.rect_stroke(
        *r,
        CornerRadius::same(12),
        Stroke::new(1.0, c32(pal.success)),
        StrokeKind::Outside,
    );

    // Pulsing dot
    let pulse = (t * 3.0).sin() as f32 * 0.3 + 0.7;
    let dot_c = Color32::from_rgba_unmultiplied(
        pal.success.r,
        pal.success.g,
        pal.success.b,
        (255.0 * pulse) as u8,
    );
    p.circle_filled(pos2(r.left() + 24.0, r.center().y), 5.0, dot_c);

    let cy = r.center().y;
    let a = egui::Align2::LEFT_CENTER;
    let pr = p.text(
        pos2(r.left() + 40.0, cy),
        a,
        &e.project_code,
        FontId::proportional(16.0),
        c32(pal.success),
    );
    p.text(
        pos2(pr.right() + 10.0, cy),
        a,
        "\u{2022}",
        FontId::proportional(10.0),
        c32(pal.fg_dim),
    );
    p.text(
        pos2(pr.right() + 22.0, cy),
        a,
        &e.task_name,
        FontId::proportional(16.0),
        c32(pal.fg_primary),
    );
    p.text(
        pos2(r.right() - 16.0, cy),
        egui::Align2::RIGHT_CENTER,
        elapsed,
        FontId::proportional(17.0),
        c32(pal.fg_bright),
    );
}

fn draw_search_bg(p: &egui::Painter, pal: &Palette, r: &Rect, t: f64) {
    let pulse = (t * 2.5).sin() as f32 * 0.2 + 0.8;
    let a = pal.accent;
    let border_c = Color32::from_rgba_unmultiplied(a.r, a.g, a.b, (255.0 * pulse) as u8);

    draw_glow(p, r, c32(pal.accent), 0.12);
    p.rect_filled(*r, CornerRadius::same(12), c32(pal.bg_input));
    p.rect_stroke(
        *r,
        CornerRadius::same(12),
        Stroke::new(2.0, border_c),
        StrokeKind::Outside,
    );
}

fn draw_row(
    p: &egui::Painter,
    pal: &Palette,
    r: &Rect,
    combo: &RankedCombo,
    idx: usize,
    sel: bool,
) {
    let proj_c = if sel {
        c32(pal.fg_bright)
    } else {
        c32(pal.fg_primary)
    };
    let task_c = if sel {
        c32(pal.fg_primary)
    } else {
        c32(pal.fg_secondary)
    };
    let sep_c = if sel {
        c32(pal.accent)
    } else {
        c32(pal.fg_dim)
    };
    let cy = r.center().y;

    let a = egui::Align2::LEFT_CENTER;
    let badge_r = Rect::from_center_size(pos2(r.left() + 22.0, cy), vec2(26.0, 26.0));
    p.rect_filled(badge_r, CornerRadius::same(7), c32(pal.badge_bg));
    p.text(
        badge_r.center(),
        egui::Align2::CENTER_CENTER,
        format!("{}", idx + 1),
        FontId::proportional(13.0),
        c32(pal.badge_fg),
    );
    let pr = p.text(
        pos2(r.left() + 44.0, cy),
        a,
        &combo.project_code,
        FontId::proportional(16.0),
        proj_c,
    );
    let sr = p.text(
        pos2(pr.right() + 8.0, cy),
        a,
        "\u{203A}",
        FontId::proportional(18.0),
        sep_c,
    );
    p.text(
        pos2(sr.right() + 8.0, cy),
        a,
        &combo.task_name,
        FontId::proportional(16.0),
        task_c,
    );
    p.text(
        pos2(r.right() - 12.0, cy),
        egui::Align2::RIGHT_CENTER,
        &combo.client_name,
        FontId::proportional(13.0),
        c32(pal.fg_dim),
    );
}

fn draw_today(p: &egui::Painter, pal: &Palette, start: Pos2, w: f32, entries: &[TimeEntry]) {
    let total: f64 = entries.iter().map(live_hours).sum();

    // Separator
    p.line_segment(
        [pos2(start.x, start.y), pos2(start.x + w, start.y)],
        Stroke::new(1.0, c32(pal.separator)),
    );

    let hy = start.y + 14.0;
    p.text(
        pos2(start.x + 6.0, hy),
        egui::Align2::LEFT_CENTER,
        "TODAY",
        FontId::proportional(12.0),
        c32(pal.fg_dim),
    );
    p.text(
        pos2(start.x + w - 6.0, hy),
        egui::Align2::RIGHT_CENTER,
        fmt_hours(total),
        FontId::proportional(13.0),
        c32(pal.fg_secondary),
    );

    for (i, e) in entries.iter().enumerate() {
        let cy = start.y + 30.0 + i as f32 * TODAY_ROW_H + TODAY_ROW_H / 2.0;
        let hours = live_hours(e);
        let tr = match (&e.started_time, &e.ended_time) {
            (Some(s), Some(end)) => {
                format!("{}-{}", &s[..5.min(s.len())], &end[..5.min(end.len())])
            }
            (Some(s), None) if !e.is_running && hours > 0.0 => {
                let end = end_from_start(s, hours);
                format!("{}-{}", &s[..5.min(s.len())], end)
            }
            (Some(s), None) => format!("{}-..", &s[..5.min(s.len())]),
            _ => String::new(),
        };
        p.text(
            pos2(start.x + 6.0, cy),
            egui::Align2::LEFT_CENTER,
            &tr,
            FontId::proportional(14.0),
            c32(pal.fg_dim),
        );
        let pr = p.text(
            pos2(start.x + 100.0, cy),
            egui::Align2::LEFT_CENTER,
            &e.project_code,
            FontId::proportional(14.0),
            c32(pal.fg_primary),
        );
        p.text(
            pos2(pr.right() + 8.0, cy),
            egui::Align2::LEFT_CENTER,
            "\u{2022}",
            FontId::proportional(9.0),
            c32(pal.fg_dim),
        );
        p.text(
            pos2(pr.right() + 18.0, cy),
            egui::Align2::LEFT_CENTER,
            &e.task_name,
            FontId::proportional(14.0),
            c32(pal.fg_secondary),
        );
        p.text(
            pos2(start.x + w - 6.0, cy),
            egui::Align2::RIGHT_CENTER,
            fmt_hours(hours),
            FontId::proportional(14.0),
            c32(pal.fg_dim),
        );
    }
}

fn draw_glow(p: &egui::Painter, rect: &Rect, color: Color32, intensity: f32) {
    for i in 0..4u8 {
        let expand = (i as f32 + 1.0) * 3.0;
        let alpha = (intensity * 60.0 / (i as f32 + 1.0)) as u8;
        let c = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha);
        let r = (14.0 + expand) as u8;
        p.rect_filled(rect.expand(expand), CornerRadius::same(r), c);
    }
}

// --- Helpers ---

fn c32(c: Color) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

fn open_db() -> Option<Db> {
    let dir = dirs::data_dir()?.join("harvester");
    std::fs::create_dir_all(&dir).ok()?;
    Db::open(&dir.join("harvester.db")).ok()
}

fn live_hours(e: &TimeEntry) -> f64 {
    if e.is_running
        && let Some(ts) = &e.timer_started_at
        && let Ok(started) = chrono::DateTime::parse_from_rfc3339(ts)
    {
        let secs = Local::now()
            .signed_duration_since(started)
            .num_seconds()
            .max(0);
        return secs as f64 / 3600.0;
    }
    e.hours
}

fn end_from_start(started: &str, hours: f64) -> String {
    let s = &started[..5.min(started.len())];
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() >= 2
        && let (Ok(h), Ok(m)) = (parts[0].parse::<u32>(), parts[1].parse::<u32>())
    {
        let total_mins = h * 60 + m + (hours * 60.0).round() as u32;
        return format!("{:02}:{:02}", (total_mins / 60) % 24, total_mins % 60);
    }
    s.to_string()
}

fn fmt_hours(hours: f64) -> String {
    let m = (hours * 60.0).round() as u32;
    format!("{}:{:02}", m / 60, m % 60)
}
