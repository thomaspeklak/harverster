use eframe::egui;
use egui::{CornerRadius, FontId, Rect, RichText, Stroke, StrokeKind, pos2, vec2};

use crate::painter::c32;
use crate::{App, SEARCH_H};

const ICON_W: f32 = 28.0;
const CHIP_H: f32 = 24.0;
const CHIP_PAD_X: f32 = 8.0;
const CHIP_GAP: f32 = 8.0;

/// Phase 2 of the main-window render: the interactive search/note bar with the
/// notepad icon button and busy/error indicator. Returns the response for the
/// text-entry widget so the caller can observe focus/changed state.
pub(crate) fn draw(app: &mut App, ui: &mut egui::Ui, cx: f32, cy: f32, cw: f32, time: f64) {
    let pal = app.pal;

    let icon_rect = Rect::from_min_size(
        pos2(cx + cw - 18.0 - ICON_W, cy + (SEARCH_H - 20.0) / 2.0),
        vec2(ICON_W, 20.0),
    );
    let icon_resp = ui
        .put(
            icon_rect,
            egui::Button::image(
                egui::Image::new(egui::include_image!(
                    "../../../assets/icons/phosphor-notepad.svg"
                ))
                .tint(c32(pal.fg_dim)),
            )
            .frame(false),
        )
        .on_hover_text("Add note (Ctrl+N)");
    if icon_resp.clicked() {
        app.enter_note_mode();
    }

    // If a history row has been staged (Shift+Enter), render a compact
    // [PROJ › TASK] chip left of the TextEdit and shrink the field width.
    let chip_text: Option<String> = app
        .search
        .staged
        .as_ref()
        .map(|st| format!("{} › {}", st.project_code, st.task_name));
    let chip_w = if let Some(text) = chip_text.as_deref() {
        let galley = ui.painter().layout_no_wrap(
            text.to_string(),
            FontId::proportional(12.0),
            c32(pal.accent),
        );
        galley.rect.width() + CHIP_PAD_X * 2.0
    } else {
        0.0
    };

    let te_left = if chip_w > 0.0 {
        cx + 18.0 + chip_w + CHIP_GAP
    } else {
        cx + 18.0
    };
    let te_right = cx + cw - 18.0 - ICON_W - 8.0;
    let te_rect = Rect::from_min_size(
        pos2(te_left, cy + (SEARCH_H - 26.0) / 2.0),
        vec2((te_right - te_left).max(40.0), 26.0),
    );

    if let Some(text) = chip_text.as_deref() {
        let chip_rect = Rect::from_min_size(
            pos2(cx + 18.0, cy + (SEARCH_H - CHIP_H) / 2.0),
            vec2(chip_w, CHIP_H),
        );
        let p = ui.painter();
        p.rect_filled(chip_rect, CornerRadius::same(6), c32(pal.bg_selected));
        p.rect_stroke(
            chip_rect,
            CornerRadius::same(6),
            Stroke::new(1.0, c32(pal.accent)),
            StrokeKind::Inside,
        );
        p.text(
            chip_rect.center(),
            egui::Align2::CENTER_CENTER,
            text,
            FontId::proportional(12.0),
            c32(pal.accent),
        );
    }

    let in_note_mode = app.search.note_prompt.is_some();
    let staged = app.search.staged.is_some();
    let (buffer_ref, hint): (&mut String, &str) = match app.search.note_prompt.as_mut() {
        Some(note) => (
            note,
            if staged {
                "Edit note · Enter to start · Esc to cancel"
            } else {
                "Note (Enter to start · Esc to cancel)"
            },
        ),
        None => (&mut app.search.query, "Search projects..."),
    };
    let resp = ui.put(
        te_rect,
        egui::TextEdit::singleline(buffer_ref)
            .font(FontId::proportional(22.0))
            .text_color(c32(pal.fg_primary))
            .desired_width(f32::INFINITY)
            .frame(egui::Frame::NONE)
            .hint_text(RichText::new(hint).color(c32(pal.fg_dim)).size(22.0)),
    );
    if !in_note_mode && resp.changed() {
        app.rerank();
    }
    if app.first {
        resp.request_focus();
        app.first = false;
    }
    if !resp.has_focus() {
        resp.request_focus();
    }

    // Busy/error indicator, pushed left of the icon.
    let indicator_x = cx + cw - 18.0 - ICON_W - 8.0;
    if let Some(label) = app.action.label {
        let dots = match ((time * 2.0) as i64).rem_euclid(4) {
            0 => "",
            1 => ".",
            2 => "..",
            _ => "...",
        };
        let p = ui.painter();
        p.text(
            pos2(indicator_x, cy + SEARCH_H / 2.0),
            egui::Align2::RIGHT_CENTER,
            format!("{label}{dots}"),
            FontId::proportional(13.0),
            c32(pal.fg_dim),
        );
    } else if let Some(err) = app.action.error.as_deref() {
        let p = ui.painter();
        p.text(
            pos2(indicator_x, cy + SEARCH_H / 2.0),
            egui::Align2::RIGHT_CENTER,
            err,
            FontId::proportional(12.0),
            c32(pal.error_color),
        );
    }
}
