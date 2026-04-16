use eframe::egui;
use egui::{FontId, Rect, RichText, pos2, vec2};

use crate::painter::c32;
use crate::{App, SEARCH_H};

const ICON_W: f32 = 28.0;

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

    let te_rect = Rect::from_min_size(
        pos2(cx + 18.0, cy + (SEARCH_H - 26.0) / 2.0),
        vec2(cw - 36.0 - ICON_W - 8.0, 26.0),
    );
    let in_note_mode = app.search.note_prompt.is_some();
    let (buffer_ref, hint): (&mut String, &str) = match app.search.note_prompt.as_mut() {
        Some(note) => (note, "Note (Enter to start · Esc to cancel)"),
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
