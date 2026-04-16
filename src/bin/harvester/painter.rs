use egui::{Color32, CornerRadius, FontId, Pos2, Rect, Stroke, StrokeKind, pos2, vec2};
use harvester::format::{end_from_start, format_hours, live_hours};
use harvester::models::{RankedCombo, TimeEntry};
use harvester::palette::{Color, Palette};

use crate::TODAY_ROW_H;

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
    p.text(
        pos2(r.right() - 16.0, cy),
        egui::Align2::RIGHT_CENTER,
        elapsed,
        FontId::proportional(17.0),
        c32(pal.fg_bright),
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
    let proj_c = if sel { c32(pal.fg_bright) } else { c32(pal.fg_primary) };
    let task_c = if sel { c32(pal.fg_primary) } else { c32(pal.fg_secondary) };
    let sep_c = if sel { c32(pal.accent) } else { c32(pal.fg_dim) };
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

pub fn draw_today(
    p: &egui::Painter,
    pal: &Palette,
    start: Pos2,
    w: f32,
    entries: &[TimeEntry],
) {
    let total: f64 = entries.iter().map(live_hours).sum();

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
        format_hours(total),
        FontId::proportional(13.0),
        c32(pal.fg_secondary),
    );

    for (i, e) in entries.iter().enumerate() {
        let cy = start.y + 30.0 + i as f32 * TODAY_ROW_H + TODAY_ROW_H / 2.0;
        let hours = live_hours(e);
        let tr = match (&e.started_time, &e.ended_time) {
            (Some(s), Some(end)) => {
                format!("{}-{}", truncate_chars(s, 5), truncate_chars(end, 5))
            }
            (Some(s), None) if !e.is_running && hours > 0.0 => {
                let end = end_from_start(s, hours);
                format!("{}-{}", truncate_chars(s, 5), end)
            }
            (Some(s), None) => format!("{}-..", truncate_chars(s, 5)),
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
            format_hours(hours),
            FontId::proportional(14.0),
            c32(pal.fg_dim),
        );
    }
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

/// Truncate `s` to at most `max_chars` Unicode scalar values.
/// Unlike byte-index slicing, this is safe for multi-byte UTF-8 strings.
fn truncate_chars(s: &str, max_chars: usize) -> &str {
    match s.char_indices().nth(max_chars) {
        Some((idx, _)) => &s[..idx],
        None => s,
    }
}

#[cfg(test)]
mod tests {
    use super::truncate_chars;

    #[test]
    fn truncate_chars_ascii_longer_than_max() {
        assert_eq!(truncate_chars("09:00", 5), "09:00");
        assert_eq!(truncate_chars("09:00:00", 5), "09:00");
    }

    #[test]
    fn truncate_chars_shorter_than_max_returns_whole_string() {
        assert_eq!(truncate_chars("hi", 5), "hi");
        assert_eq!(truncate_chars("", 5), "");
    }

    #[test]
    fn truncate_chars_multibyte_utf8_boundary() {
        // emoji are 4 bytes each; byte-slicing at index 5 would panic here
        let s = "🕐🕑🕒🕓🕔extra";
        assert_eq!(truncate_chars(s, 5), "🕐🕑🕒🕓🕔");
        // exactly max_chars → returns the full string unchanged
        let s2 = "🕐🕑🕒🕓🕔";
        assert_eq!(truncate_chars(s2, 5), s2);
    }
}
