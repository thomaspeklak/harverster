use chrono::NaiveDate;
use eframe::egui;
use egui::{CornerRadius, Rect, pos2, vec2};
use harvester::format::live_hours;
use harvester::models::TimeEntry;

use crate::App;
use crate::painter::{c32, draw_day_header, draw_glow, draw_history_row};
use crate::{HISTORY_AREA_H, HISTORY_DAY_HEADER_H, HISTORY_ROW_H};

#[derive(Copy, Clone)]
pub(crate) enum FlatRow {
    Header { date: NaiveDate, total_hours: f64 },
    Entry { entry_idx: usize },
}

impl FlatRow {
    pub(crate) fn height(&self) -> f32 {
        match self {
            FlatRow::Header { .. } => HISTORY_DAY_HEADER_H,
            FlatRow::Entry { .. } => HISTORY_ROW_H,
        }
    }
}

/// Flat row list ordered by the visual layout. Day headers are interleaved
/// before their entries so a single y-cursor can walk the content region.
pub(crate) fn build_flat_rows(entries: &[TimeEntry]) -> (Vec<FlatRow>, usize, f32) {
    let mut out: Vec<FlatRow> = Vec::with_capacity(entries.len() + 8);
    let mut entry_count = 0usize;
    let mut i = 0;
    while i < entries.len() {
        let date = entries[i].spent_date;
        let group_start = i;
        let mut total = 0.0;
        while i < entries.len() && entries[i].spent_date == date {
            total += live_hours(&entries[i]);
            i += 1;
        }
        out.push(FlatRow::Header {
            date,
            total_hours: total,
        });
        for j in group_start..i {
            out.push(FlatRow::Entry { entry_idx: j });
            entry_count += 1;
        }
    }
    let content_h: f32 = out.iter().map(|r| r.height()).sum::<f32>() + 12.0;
    (out, entry_count, content_h)
}

/// Walk `flat` once and return `(history_idx, content_y, height)` for the
/// nth selectable entry. `None` if `sel` is past the last entry row.
pub(crate) fn nth_entry(flat: &[FlatRow], sel: usize) -> Option<(usize, f32, f32)> {
    let mut y = 0.0f32;
    let mut seen = 0usize;
    for row in flat {
        let h = row.height();
        if let FlatRow::Entry { entry_idx } = row {
            if seen == sel {
                return Some((*entry_idx, y, h));
            }
            seen += 1;
        }
        y += h;
    }
    None
}

pub(crate) fn visible_rows() -> usize {
    (HISTORY_AREA_H / HISTORY_ROW_H) as usize
}

pub(crate) fn render(app: &mut App, ui: &mut egui::Ui, cx: f32, cy: f32, cw: f32) {
    let pal = app.pal;
    let viewport = Rect::from_min_size(pos2(cx, cy), vec2(cw, HISTORY_AREA_H));
    let total_entries = app.history.entry_count;
    let content_h = app.history.content_h;

    let prev_sel = app.history.sel;
    if app.history.sel >= total_entries && total_entries > 0 {
        app.history.sel = total_entries - 1;
    } else if total_entries == 0 {
        app.history.sel = 0;
    }
    if app.history.sel != prev_sel {
        app.refresh_sel_row_y();
    }

    let resp = ui.interact(
        viewport,
        ui.id().with("history_scroll"),
        egui::Sense::click_and_drag().union(egui::Sense::hover()),
    );
    if resp.hovered() {
        let dy = ui.ctx().input(|i| i.smooth_scroll_delta.y);
        app.history.scroll_y -= dy;
    }

    if app.history.needs_ensure_visible {
        if let Some((row_y, row_h)) = app.history.sel_row_y {
            let bot = row_y + row_h;
            if row_y < app.history.scroll_y {
                app.history.scroll_y = row_y;
            } else if bot > app.history.scroll_y + HISTORY_AREA_H {
                app.history.scroll_y = bot - HISTORY_AREA_H;
            }
        }
        app.history.needs_ensure_visible = false;
    }

    let max_scroll = (content_h - HISTORY_AREA_H).max(0.0);
    app.history.scroll_y = app.history.scroll_y.clamp(0.0, max_scroll);

    if content_h > HISTORY_AREA_H
        && app.history.scroll_y + HISTORY_AREA_H >= content_h - 40.0
        && !app.history.history_exhausted
    {
        app.extend_history();
    }

    if let Some((row_y, _)) = app.history.sel_row_y {
        app.history.sel_y += (row_y - app.history.sel_y) * 0.3;
    }

    // Hit-test only entry rows overlapping the viewport; flat rows are in
    // visual order so we can break once y clears the bottom edge.
    {
        let mut clicked_sel: Option<usize> = None;
        let mut secondary_sel: Option<usize> = None;
        let mut y = -app.history.scroll_y + 6.0;
        let mut entry_idx = 0usize;
        let history_len = app.cache.history.len();
        for row in &app.history.flat {
            let h = row.height();
            let row_top = viewport.min.y + y;
            if row_top > viewport.max.y {
                break;
            }
            if row_top + h >= viewport.min.y
                && let FlatRow::Entry { entry_idx: hi } = row
                && *hi < history_len
            {
                let row_rect = Rect::from_min_size(
                    pos2(viewport.min.x + 6.0, row_top),
                    vec2(viewport.width() - 12.0, h),
                );
                let id = ui.id().with(("hist_row", entry_idx));
                let row_resp = ui.interact(row_rect, id, egui::Sense::click());
                if row_resp.hovered() && !app.cache.history[*hi].notes.is_empty() {
                    row_resp
                        .clone()
                        .on_hover_text(&app.cache.history[*hi].notes);
                }
                if row_resp.clicked() {
                    clicked_sel = Some(entry_idx);
                } else if row_resp.secondary_clicked() {
                    secondary_sel = Some(entry_idx);
                }
            }
            if matches!(row, FlatRow::Entry { .. }) {
                entry_idx += 1;
            }
            y += h;
        }
        if let Some(i) = clicked_sel {
            app.history.sel = i;
            app.refresh_sel_row_y();
            app.start_timer_from_history(i);
        } else if let Some(i) = secondary_sel {
            app.history.sel = i;
            app.refresh_sel_row_y();
            app.stage_timer_from_history(i);
        }
    }

    let p = ui.painter();
    p.rect_filled(viewport, CornerRadius::same(12), c32(pal.bg_surface));

    if app.cache.history.is_empty() {
        p.text(
            viewport.center(),
            egui::Align2::CENTER_CENTER,
            format!("No entries in the last {} days", crate::EAGER_DAYS),
            egui::FontId::proportional(13.0),
            c32(pal.fg_dim),
        );
        return;
    }

    let clipped = p.with_clip_rect(viewport);

    if total_entries > 0 {
        let sel_rect = Rect::from_min_size(
            pos2(
                viewport.min.x + 6.0,
                viewport.min.y + 6.0 + app.history.sel_y - app.history.scroll_y,
            ),
            vec2(viewport.width() - 12.0, HISTORY_ROW_H),
        );
        if sel_rect.max.y > viewport.min.y && sel_rect.min.y < viewport.max.y {
            draw_glow(&clipped, &sel_rect, c32(pal.accent), 0.18);
            clipped.rect_filled(sel_rect, CornerRadius::same(8), c32(pal.bg_selected));
            let bar = Rect::from_min_size(
                pos2(sel_rect.left() + 3.0, sel_rect.center().y - 10.0),
                vec2(3.0, 20.0),
            );
            clipped.rect_filled(bar, CornerRadius::same(2), c32(pal.accent));
        }
    }

    let mut y = viewport.min.y + 6.0 - app.history.scroll_y;
    let mut entry_seen = 0usize;
    for row in &app.history.flat {
        let h = row.height();
        if y > viewport.max.y {
            break;
        }
        if y + h >= viewport.min.y {
            let rect = Rect::from_min_size(
                pos2(viewport.min.x + 6.0, y),
                vec2(viewport.width() - 12.0, h),
            );
            match row {
                FlatRow::Header { date, total_hours } => {
                    draw_day_header(&clipped, &pal, &rect, *date, *total_hours);
                }
                FlatRow::Entry { entry_idx } => {
                    let is_sel = entry_seen == app.history.sel;
                    let entry = &app.cache.history[*entry_idx];
                    draw_history_row(&clipped, &pal, &rect, entry, is_sel);
                }
            }
        }
        if matches!(row, FlatRow::Entry { .. }) {
            entry_seen += 1;
        }
        y += h;
    }
}
