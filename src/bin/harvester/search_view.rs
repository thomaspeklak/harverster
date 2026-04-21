use eframe::egui;
use egui::{CornerRadius, Rect, pos2, vec2};

use crate::App;
use crate::painter::{c32, draw_glow, draw_row};
use crate::{MAX_VISIBLE, ROW_H};

/// Render the Search tab body: row hit-testing + results list. Called after
/// the running-row and search-bar have been drawn. `cy` is the y-cursor at
/// the top of the available area for results.
pub(crate) fn render(app: &mut App, ui: &mut egui::Ui, cx: f32, cy: f32, cw: f32) {
    let pal = app.pal;

    // Phase 2b: interactive row hit-testing. Must run before the painter
    // borrow below. Left click starts immediately; right click enters note
    // mode for the clicked row.
    let n = app.search.filtered.len().min(MAX_VISIBLE);
    if n > 0 {
        let rr = Rect::from_min_size(pos2(cx, cy), vec2(cw, n as f32 * ROW_H + 12.0));
        let mut click: Option<(usize, bool)> = None;
        for i in 0..n {
            let row_rect = Rect::from_min_size(
                pos2(rr.left() + 4.0, rr.top() + 6.0 + i as f32 * ROW_H),
                vec2(rr.width() - 8.0, ROW_H),
            );
            let id = ui.id().with(("combo_row", i));
            let resp = ui.interact(row_rect, id, egui::Sense::click());
            if resp.clicked() {
                click = Some((i, false));
            } else if resp.secondary_clicked() {
                click = Some((i, true));
            }
        }
        if let Some((i, right)) = click {
            app.search.sel = i;
            if right {
                app.enter_note_mode();
            } else {
                app.start_timer(false);
            }
        }
    }

    // Phase 3: paint results + today (immutable painter).
    let p = ui.painter();
    let n = app.search.filtered.len().min(MAX_VISIBLE);
    if n > 0 {
        let rh = n as f32 * ROW_H + 12.0;
        let rr = Rect::from_min_size(pos2(cx, cy), vec2(cw, rh));
        p.rect_filled(rr, CornerRadius::same(12), c32(pal.bg_surface));

        let sel_rect = Rect::from_min_size(
            pos2(rr.left() + 4.0, rr.top() + 6.0 + app.search.sel_y),
            vec2(rr.width() - 8.0, ROW_H),
        );
        draw_glow(p, &sel_rect, c32(pal.accent), 0.25);
        p.rect_filled(sel_rect, CornerRadius::same(10), c32(pal.bg_selected));

        let bar = Rect::from_min_size(
            pos2(sel_rect.left() + 3.0, sel_rect.center().y - 14.0),
            vec2(3.0, 28.0),
        );
        p.rect_filled(bar, CornerRadius::same(2), c32(pal.accent));

        for (i, ranked) in app.search.filtered.iter().take(n).enumerate() {
            let combo = &app.cache.combos[ranked.index];
            let row_rect = Rect::from_min_size(
                pos2(rr.left() + 4.0, rr.top() + 6.0 + i as f32 * ROW_H),
                vec2(rr.width() - 8.0, ROW_H),
            );
            draw_row(p, &pal, &row_rect, combo, i, i == app.search.sel);
        }
    }
}
