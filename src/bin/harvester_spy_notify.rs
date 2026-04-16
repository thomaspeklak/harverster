use eframe::egui;
use egui::{
    Color32, CornerRadius, FontId, Frame, Margin, Order, Rect, RichText, Stroke, pos2, vec2,
};
use harvester::palette::{self, Color, Palette};
use harvester::spy::prompt_core::{self, PROMPT_MAX_VISIBLE, PromptActionOutcome, PromptCore};
use harvester::user_config::{self, SpyPopupPosition, SpySettings};
use std::sync::Arc;
use std::time::{Duration, Instant};

const CARD_WIDTH: f32 = 520.0;
const ROW_H: f32 = 48.0;

fn main() -> eframe::Result {
    let _ = env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("harvester=info"),
    )
    .is_test(false)
    .try_init();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("harvester-spy-notify")
            .with_title("harvester-spy-notify")
            .with_taskbar(false)
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_inner_size([CARD_WIDTH, 360.0])
            .with_resizable(false)
            .with_window_type(egui::X11WindowType::Notification),
        ..Default::default()
    };

    eframe::run_native(
        "harvester-spy-notify",
        options,
        Box::new(|cc| Ok(Box::new(SpyPromptApp::new(cc)))),
    )
}

struct SpyPromptApp {
    core: PromptCore,
    pal: Palette,
    spy_settings: SpySettings,

    first: bool,
    slide_started: Instant,
}

impl SpyPromptApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_font(cc);
        install_visuals(cc);

        let theme = user_config::load_theme_settings().unwrap_or_default();
        let (spy_settings, _) = user_config::load_spy_settings()
            .unwrap_or((SpySettings::default(), Default::default()));

        let pal = palette::generate_with_accent(
            theme.foreground,
            theme.background,
            theme.opacity,
            theme.accent,
        );

        Self {
            core: PromptCore::load_from_environment(),
            pal,
            spy_settings,
            first: true,
            slide_started: Instant::now(),
        }
    }

    fn card_height(&self, rows: usize) -> f32 {
        let mut h = 18.0; // top padding
        h += 48.0; // heading block
        h += 44.0; // search
        h += 10.0;
        h += (rows.max(1) as f32) * ROW_H + 10.0;
        h += 34.0; // action row
        if self.core.status_line().is_some() {
            h += 22.0;
        }
        h += 18.0; // bottom padding
        h.clamp(260.0, 540.0)
    }

    fn card_rect(&self, screen: Rect, card_height: f32) -> Rect {
        let margin = self.spy_settings.popup_margin_px;
        let target_x = match self.spy_settings.popup_position {
            SpyPopupPosition::BottomRight | SpyPopupPosition::TopRight => {
                screen.right() - CARD_WIDTH - margin
            }
            SpyPopupPosition::BottomLeft | SpyPopupPosition::TopLeft => screen.left() + margin,
        };

        let target_y = match self.spy_settings.popup_position {
            SpyPopupPosition::BottomRight | SpyPopupPosition::BottomLeft => {
                screen.bottom() - card_height - margin
            }
            SpyPopupPosition::TopRight | SpyPopupPosition::TopLeft => screen.top() + margin,
        };

        let start_x = match self.spy_settings.popup_position {
            SpyPopupPosition::BottomRight | SpyPopupPosition::TopRight => screen.right() + 12.0,
            SpyPopupPosition::BottomLeft | SpyPopupPosition::TopLeft => {
                screen.left() - CARD_WIDTH - 12.0
            }
        };

        let duration = Duration::from_millis(self.spy_settings.popup_slide_ms);
        let t = if duration.is_zero() {
            1.0
        } else {
            (self.slide_started.elapsed().as_secs_f32() / duration.as_secs_f32()).clamp(0.0, 1.0)
        };
        let eased = 1.0 - (1.0 - t).powi(3);
        let x = start_x + (target_x - start_x) * eased;

        Rect::from_min_size(pos2(x, target_y), vec2(CARD_WIDTH, card_height))
    }
}

impl eframe::App for SpyPromptApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn ui(&mut self, _ui: &mut egui::Ui, _frame: &mut eframe::Frame) {}

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.core.clamp_selection();
        let mut candidates = self.core.visible_candidates();

        let esc = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let enter = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        let up = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp));
        let down = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown));

        if esc {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if up {
            self.core.move_up();
        }
        if down {
            self.core.move_down();
        }
        if enter {
            if matches!(self.core.apply_selected(), PromptActionOutcome::Close) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
        }

        let screen = ctx.input(|i| i.viewport_rect());
        let card_h = self.card_height(candidates.len());
        let card_rect = self.card_rect(screen, card_h);

        if ctx.input(|i| i.pointer.any_click())
            && let Some(pos) = ctx.input(|i| i.pointer.interact_pos())
            && !card_rect.contains(pos)
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        egui::Area::new("spy-popup-card".into())
            .order(Order::Foreground)
            .fixed_pos(card_rect.min)
            .show(ctx, |ui| {
                ui.set_min_size(card_rect.size());

                Frame::new()
                    .fill(c32(self.pal.bg_base))
                    .stroke(Stroke::new(1.0, c32(self.pal.border)))
                    .corner_radius(CornerRadius::same(14))
                    .inner_margin(Margin::symmetric(14, 12))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(self.core.heading_text())
                                .size(17.0)
                                .color(c32(self.pal.fg_primary)),
                        );
                        ui.label(
                            RichText::new("Type to search all Harvest tasks")
                                .size(12.0)
                                .color(c32(self.pal.fg_dim)),
                        );
                        ui.add_space(8.0);

                        let mut search = self.core.search().to_string();
                        let response = ui.add(
                            egui::TextEdit::singleline(&mut search)
                                .hint_text("Search tasks…")
                                .font(FontId::proportional(19.0))
                                .desired_width(f32::INFINITY),
                        );
                        if response.changed() {
                            self.core.set_search(search);
                            candidates = self.core.visible_candidates();
                        }
                        if self.first {
                            response.request_focus();
                            self.first = false;
                        }

                        ui.add_space(8.0);
                        egui::ScrollArea::vertical()
                            .max_height(ROW_H * PROMPT_MAX_VISIBLE as f32 + 8.0)
                            .show(ui, |ui| {
                                if candidates.is_empty() {
                                    ui.label(
                                        RichText::new("No matching tasks")
                                            .size(13.0)
                                            .color(c32(self.pal.fg_dim)),
                                    );
                                    return;
                                }

                                for (idx, candidate) in candidates.iter().enumerate() {
                                    let selected = idx == self.core.selected_index();
                                    let fill = if selected {
                                        c32(self.pal.bg_selected)
                                    } else {
                                        c32(self.pal.bg_surface)
                                    };

                                    let row = Frame::new()
                                        .fill(fill)
                                        .corner_radius(CornerRadius::same(10))
                                        .inner_margin(Margin::symmetric(10, 8));

                                    row.show(ui, |ui| {
                                        let response = ui.selectable_label(
                                            selected,
                                            RichText::new(prompt_core::format_candidate(candidate))
                                                .size(16.0)
                                                .color(c32(self.pal.fg_primary)),
                                        );
                                        if response.clicked() {
                                            self.core.select(idx);
                                        }
                                        if !candidate.client_name.trim().is_empty() {
                                            ui.label(
                                                RichText::new(&candidate.client_name)
                                                    .size(12.0)
                                                    .color(c32(self.pal.fg_dim)),
                                            );
                                        }
                                    });
                                    ui.add_space(4.0);
                                }
                            });

                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui.button("Fix note").clicked()
                                && matches!(self.core.fix_note(), PromptActionOutcome::Close)
                            {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                            if ui.button("Pause 30m").clicked()
                                && matches!(self.core.pause_30m(), PromptActionOutcome::Close)
                            {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                            if ui.button("Dismiss").clicked() {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        });

                        if let Some(status) = self.core.status_line() {
                            ui.add_space(6.0);
                            ui.label(RichText::new(status).size(12.0).color(c32(self.pal.fg_dim)));
                        }
                    });
            });

        ctx.request_repaint_after(Duration::from_millis(16));
    }
}

fn install_font(cc: &eframe::CreationContext<'_>) {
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
}

fn install_visuals(cc: &eframe::CreationContext<'_>) {
    let mut vis = egui::Visuals::dark();
    vis.panel_fill = Color32::TRANSPARENT;
    vis.window_fill = Color32::TRANSPARENT;
    cc.egui_ctx.set_visuals(vis);
}

fn c32(c: Color) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}
