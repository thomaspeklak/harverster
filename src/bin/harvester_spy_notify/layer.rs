use gtk::ApplicationWindow;
use gtk::glib;
use gtk::prelude::*;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use harvester::user_config::{SpyPopupPosition, SpySettings};
use std::time::{Duration, Instant};

pub const CARD_WIDTH: i32 = 520;

pub fn setup_layer_shell(window: &ApplicationWindow, spy_settings: &SpySettings) {
    let margin = spy_settings.popup_margin_px.round() as i32;

    window.init_layer_shell();
    window.set_namespace(Some("harvester-spy-notify"));
    window.set_layer(Layer::Overlay);
    window.set_keyboard_mode(KeyboardMode::OnDemand);
    window.set_exclusive_zone(0);

    window.set_anchor(Edge::Top, false);
    window.set_anchor(Edge::Bottom, false);
    window.set_anchor(Edge::Left, false);
    window.set_anchor(Edge::Right, false);

    match spy_settings.popup_position {
        SpyPopupPosition::BottomRight => {
            window.set_anchor(Edge::Bottom, true);
            window.set_anchor(Edge::Right, true);
            window.set_margin(Edge::Bottom, margin);
            window.set_margin(Edge::Right, margin);
        }
        SpyPopupPosition::BottomLeft => {
            window.set_anchor(Edge::Bottom, true);
            window.set_anchor(Edge::Left, true);
            window.set_margin(Edge::Bottom, margin);
            window.set_margin(Edge::Left, margin);
        }
        SpyPopupPosition::TopRight => {
            window.set_anchor(Edge::Top, true);
            window.set_anchor(Edge::Right, true);
            window.set_margin(Edge::Top, margin);
            window.set_margin(Edge::Right, margin);
        }
        SpyPopupPosition::TopLeft => {
            window.set_anchor(Edge::Top, true);
            window.set_anchor(Edge::Left, true);
            window.set_margin(Edge::Top, margin);
            window.set_margin(Edge::Left, margin);
        }
    }
}

pub fn apply_slide_margin_animation(window: &ApplicationWindow, spy_settings: &SpySettings) {
    let duration = Duration::from_millis(spy_settings.popup_slide_ms);
    if duration.is_zero() {
        return;
    }

    let final_margin = spy_settings.popup_margin_px.round() as i32;
    let start_margin = final_margin - CARD_WIDTH - 16;

    let edge = match spy_settings.popup_position {
        SpyPopupPosition::BottomRight | SpyPopupPosition::TopRight => Edge::Right,
        SpyPopupPosition::BottomLeft | SpyPopupPosition::TopLeft => Edge::Left,
    };

    window.set_margin(edge, start_margin);

    let window = window.clone();
    let start = Instant::now();

    glib::timeout_add_local(Duration::from_millis(16), move || {
        let t = (start.elapsed().as_secs_f32() / duration.as_secs_f32()).clamp(0.0, 1.0);
        let eased = 1.0 - (1.0 - t).powi(3);
        let margin =
            (start_margin as f32 + (final_margin - start_margin) as f32 * eased).round() as i32;
        window.set_margin(edge, margin);

        if t >= 1.0 {
            glib::ControlFlow::Break
        } else {
            glib::ControlFlow::Continue
        }
    });
}
