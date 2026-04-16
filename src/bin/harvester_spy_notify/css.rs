use gtk::gdk;
use gtk::prelude::*;
use harvester::palette::{Color, Palette};

pub fn install_css(palette: &Palette) {
    let css = palette_to_css(palette);

    let provider = gtk::CssProvider::new();
    provider.load_from_data(&css);

    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn palette_to_css(palette: &Palette) -> String {
    format!(
        r#".spy-window {{ background-color: transparent; }}
.spy-card {{ background-color: {}; border: 1px solid {}; border-radius: 14px; padding: 12px 14px; }}
.spy-heading {{ color: {}; font-size: 17px; font-weight: 600; }}
.spy-subheading {{ color: {}; font-size: 12px; }}
.spy-search, .spy-note-entry {{ color: {search_fg}; background-color: {search_bg}; border: 1px solid {search_border}; border-radius: 10px; padding: 8px; font-size: 18px; }}
.spy-note-entry {{ font-size: 15px; }}
.spy-list, .spy-list row, .spy-list row:selected, .spy-empty-row {{ border: none; }}
.spy-list row, .spy-empty-row {{ background-color: {}; border-radius: 10px; margin-top: 2px; margin-bottom: 2px; min-height: 44px; padding: 6px 10px; }}
.spy-list row:selected {{ background-color: {}; }}
.spy-row-title {{ color: {}; font-size: 15px; font-weight: 500; }}
.spy-row-subtitle, .spy-empty-label, .spy-status {{ color: {}; font-size: 12px; }}
button.spy-action {{ background-color: {}; color: {}; border: 1px solid {}; border-radius: 8px; padding: 5px 10px; }}
button.spy-action:hover {{ background-color: {}; }}
button.spy-icon-btn {{ padding: 4px 8px; }}
.spy-note-row {{ padding: 2px 0; }}
"#,
        css_color(palette.bg_base),
        css_color(palette.border),
        css_color(palette.fg_primary),
        css_color(palette.fg_dim),
        css_color(palette.bg_surface),
        css_color(palette.bg_selected),
        css_color(palette.fg_primary),
        css_color(palette.fg_dim),
        css_color(palette.bg_surface),
        css_color(palette.fg_primary),
        css_color(palette.border),
        css_color(palette.bg_selected),
        search_fg = css_color(palette.fg_primary),
        search_bg = css_color(palette.bg_input),
        search_border = css_color(palette.border),
    )
}

fn css_color(c: Color) -> String {
    format!("rgba({}, {}, {}, {:.3})", c.r, c.g, c.b, c.a as f32 / 255.0)
}
