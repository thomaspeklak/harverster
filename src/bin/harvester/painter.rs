use chrono::NaiveDate;
use egui::{Color32, CornerRadius, FontId, Rect, Stroke, StrokeKind, pos2, vec2};
use harvester::format::{end_from_start, format_hm, format_hours, live_hours};
use harvester::models::{RankedCombo, TimeEntry};
use harvester::palette::{Color, Palette};

pub fn draw_running(
    p: &egui::Painter,
    pal: &Palette,
    r: &Rect,
    e: &TimeEntry,
    elapsed: &str,
    t: f64,
) {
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
    let elapsed_r = p.text(
        pos2(r.right() - 16.0, cy),
        egui::Align2::RIGHT_CENTER,
        elapsed,
        FontId::proportional(17.0),
        c32(pal.fg_bright),
    );
    p.text(
        pos2(elapsed_r.left() - 10.0, cy),
        egui::Align2::RIGHT_CENTER,
        "Ctrl+S",
        FontId::proportional(12.0),
        c32(pal.fg_dim),
    );
}

pub fn draw_search_bg(p: &egui::Painter, pal: &Palette, r: &Rect, t: f64) {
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

pub fn draw_row(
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

pub fn draw_day_header(
    p: &egui::Painter,
    pal: &Palette,
    r: &Rect,
    date: NaiveDate,
    total_hours: f64,
) {
    let cy = r.center().y;
    let label = date.format("%a %-d %b").to_string();
    p.text(
        pos2(r.left() + 6.0, cy),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.0),
        c32(pal.fg_dim),
    );
    if total_hours > 0.0 {
        p.text(
            pos2(r.right() - 6.0, cy),
            egui::Align2::RIGHT_CENTER,
            format_hours(total_hours),
            FontId::proportional(12.0),
            c32(pal.fg_secondary),
        );
    }
    p.line_segment(
        [
            pos2(r.left() + 6.0, r.bottom() - 1.0),
            pos2(r.right() - 6.0, r.bottom() - 1.0),
        ],
        Stroke::new(1.0, c32(pal.separator)),
    );
}

pub fn draw_history_row(
    p: &egui::Painter,
    pal: &Palette,
    r: &Rect,
    entry: &TimeEntry,
    is_sel: bool,
) {
    let cy = r.center().y;
    let hours = live_hours(entry);
    let time_range = match (entry.started_time, entry.ended_time) {
        (Some(s), Some(end)) => format!("{}–{}", format_hm(s), format_hm(end)),
        (Some(s), None) if hours > 0.0 => {
            let end = end_from_start(s, hours);
            format!("{}–{}", format_hm(s), format_hm(end))
        }
        (Some(s), None) => format!("{}–..", format_hm(s)),
        _ => String::from(" "),
    };

    let proj_c = if is_sel {
        c32(pal.fg_bright)
    } else {
        c32(pal.fg_primary)
    };
    let sep_c = if is_sel {
        c32(pal.accent)
    } else {
        c32(pal.fg_dim)
    };
    let task_c = if is_sel {
        c32(pal.fg_primary)
    } else {
        c32(pal.fg_secondary)
    };

    let a = egui::Align2::LEFT_CENTER;
    p.text(
        pos2(r.left() + 6.0, cy),
        a,
        &time_range,
        FontId::proportional(13.0),
        c32(pal.fg_dim),
    );
    let pr = p.text(
        pos2(r.left() + 104.0, cy),
        a,
        &entry.project_code,
        FontId::proportional(14.0),
        proj_c,
    );
    let sr = p.text(
        pos2(pr.right() + 8.0, cy),
        a,
        "\u{203A}",
        FontId::proportional(16.0),
        sep_c,
    );
    let tr = p.text(
        pos2(sr.right() + 8.0, cy),
        a,
        &entry.task_name,
        FontId::proportional(14.0),
        task_c,
    );
    let hours_text = format_hours(hours);
    let hours_r = p.text(
        pos2(r.right() - 6.0, cy),
        egui::Align2::RIGHT_CENTER,
        &hours_text,
        FontId::proportional(13.0),
        c32(pal.fg_dim),
    );
    if !entry.notes.is_empty() {
        // Notes area lives between the task-name column and the hours label on the
        // right. Truncate with ellipsis to keep the row height uniform.
        let note_min_x = tr.right() + 12.0;
        let note_max_x = hours_r.left() - 10.0;
        let avail = note_max_x - note_min_x;
        if avail > 20.0 {
            let truncated = truncate_to_width(p, &entry.notes, FontId::proportional(13.0), avail);
            p.text(
                pos2(note_min_x, cy),
                a,
                truncated,
                FontId::proportional(13.0),
                c32(pal.fg_dim),
            );
        }
    }
}

fn truncate_to_width(p: &egui::Painter, s: &str, font: FontId, max_w: f32) -> String {
    let galley = p.layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE);
    if galley.rect.width() <= max_w {
        return s.to_string();
    }
    let ellipsis = "…";
    let mut lo = 0usize;
    let mut hi = s.chars().count();
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let candidate: String = s.chars().take(mid).collect::<String>() + ellipsis;
        let g = p.layout_no_wrap(candidate, font.clone(), Color32::WHITE);
        if g.rect.width() <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    s.chars().take(lo).collect::<String>() + ellipsis
}

pub fn draw_glow(p: &egui::Painter, rect: &Rect, color: Color32, intensity: f32) {
    for i in 0..4u8 {
        let expand = (i as f32 + 1.0) * 3.0;
        let alpha = (intensity * 60.0 / (i as f32 + 1.0)) as u8;
        let c = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha);
        let r = (14.0 + expand) as u8;
        p.rect_filled(rect.expand(expand), CornerRadius::same(r), c);
    }
}

pub fn c32(c: Color) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}
