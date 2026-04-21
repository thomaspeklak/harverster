use eframe::egui;
use egui::{Align2, CornerRadius, FontId, Rect, Stroke, StrokeKind, pos2, vec2};
use harvester::palette::Palette;

use crate::app_state::ViewTab;
use crate::painter::c32;

/// Draw the bottom tab bar and return a click outcome (which tab was clicked, if any).
/// `rect` is the full bar rect; tabs are sized to share width with a small gap.
pub(crate) fn draw(
    ui: &mut egui::Ui,
    pal: &Palette,
    rect: Rect,
    active: ViewTab,
    history_count: usize,
) -> Option<ViewTab> {
    let gap = 8.0;
    let w = (rect.width() - gap) * 0.5;
    let search_rect = Rect::from_min_size(rect.min, vec2(w, rect.height()));
    let history_rect = Rect::from_min_size(
        pos2(rect.min.x + w + gap, rect.min.y),
        vec2(w, rect.height()),
    );

    let search_resp = ui.interact(
        search_rect,
        ui.id().with("tab_search"),
        egui::Sense::click(),
    );
    let history_resp = ui.interact(
        history_rect,
        ui.id().with("tab_history"),
        egui::Sense::click(),
    );

    let p = ui.painter();
    draw_pill(
        p,
        pal,
        search_rect,
        "Search",
        active == ViewTab::Search,
        search_resp.hovered(),
        None,
    );
    draw_pill(
        p,
        pal,
        history_rect,
        "History",
        active == ViewTab::History,
        history_resp.hovered(),
        Some(history_count),
    );

    if search_resp.clicked() {
        Some(ViewTab::Search)
    } else if history_resp.clicked() {
        Some(ViewTab::History)
    } else {
        None
    }
}

fn draw_pill(
    p: &egui::Painter,
    pal: &Palette,
    r: Rect,
    label: &str,
    active: bool,
    hovered: bool,
    count: Option<usize>,
) {
    let fill = if active {
        pal.bg_selected
    } else if hovered {
        pal.bg_surface
    } else {
        pal.bg_base
    };
    p.rect_filled(r, CornerRadius::same(8), c32(fill));
    if active {
        p.rect_stroke(
            r,
            CornerRadius::same(8),
            Stroke::new(1.0, c32(pal.accent)),
            StrokeKind::Inside,
        );
    } else {
        p.rect_stroke(
            r,
            CornerRadius::same(8),
            Stroke::new(1.0, c32(pal.border)),
            StrokeKind::Inside,
        );
    }

    let fg = if active {
        pal.fg_bright
    } else {
        pal.fg_secondary
    };
    let text = match count {
        Some(n) if n > 0 => format!("{label} · {n}"),
        _ => label.to_string(),
    };
    p.text(
        r.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(13.0),
        c32(fg),
    );

    if active {
        // Accent underline — 2px bar flush with the bottom-inside of the pill.
        let bar = Rect::from_min_size(
            pos2(r.left() + 10.0, r.bottom() - 3.0),
            vec2(r.width() - 20.0, 2.0),
        );
        p.rect_filled(bar, CornerRadius::same(1), c32(pal.accent));
    }
}
