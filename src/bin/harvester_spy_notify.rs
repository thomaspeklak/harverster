use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;
use gtk::{Application, ApplicationWindow, Orientation};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use harvester::palette::{self, Color, Palette};
use harvester::spy::prompt_core::{self, PromptActionOutcome, PromptCore};
use harvester::user_config::{self, SpyPopupPosition, SpySettings};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

const CARD_WIDTH: i32 = 520;

fn main() {
    let _ = env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("harvester=info"),
    )
    .is_test(false)
    .try_init();

    let app = Application::builder()
        .application_id("dev.harvester.spy.notify.wayland")
        .build();

    app.connect_activate(build_ui);
    let _ = app.run();
}

fn build_header(heading_text: &str) -> gtk::Box {
    let header = gtk::Box::new(Orientation::Vertical, 4);

    let heading = gtk::Label::new(Some(heading_text));
    heading.set_xalign(0.0);
    heading.add_css_class("spy-heading");

    let subheading = gtk::Label::new(Some("Type to search all Harvest tasks"));
    subheading.set_xalign(0.0);
    subheading.add_css_class("spy-subheading");

    header.append(&heading);
    header.append(&subheading);
    header
}

fn build_candidate_rows(
    core: &Rc<RefCell<PromptCore>>,
    listbox: &gtk::ListBox,
) {
    while let Some(child) = listbox.first_child() {
        listbox.remove(&child);
    }

    let (candidates, selected_idx) = {
        let snapshot = core.borrow();
        (snapshot.visible_candidates(), snapshot.selected_index())
    };

    if candidates.is_empty() {
        let row = gtk::ListBoxRow::new();
        row.set_activatable(false);
        row.set_selectable(false);
        row.add_css_class("spy-empty-row");

        let label = gtk::Label::new(Some("No matching tasks"));
        label.set_xalign(0.0);
        label.add_css_class("spy-empty-label");
        row.set_child(Some(&label));

        listbox.append(&row);
    } else {
        for candidate in &candidates {
            let row = gtk::ListBoxRow::new();
            row.add_css_class("spy-row");

            let body = gtk::Box::new(Orientation::Vertical, 2);

            let title = gtk::Label::new(Some(&prompt_core::format_candidate(candidate)));
            title.set_xalign(0.0);
            title.add_css_class("spy-row-title");
            body.append(&title);

            if !candidate.client_name.trim().is_empty() {
                let subtitle = gtk::Label::new(Some(&candidate.client_name));
                subtitle.set_xalign(0.0);
                subtitle.add_css_class("spy-row-subtitle");
                body.append(&subtitle);
            }

            row.set_child(Some(&body));
            listbox.append(&row);
        }

        if let Some(row) = listbox.row_at_index(selected_idx as i32) {
            listbox.select_row(Some(&row));
        }
    }
}

fn build_action_buttons() -> (gtk::Box, gtk::Button, gtk::Button, gtk::Button) {
    let actions = gtk::Box::new(Orientation::Horizontal, 8);
    let fix_note = gtk::Button::with_label("Fix note");
    let pause = gtk::Button::with_label("Pause 30m");
    let dismiss = gtk::Button::with_label("Dismiss");
    fix_note.add_css_class("spy-action");
    pause.add_css_class("spy-action");
    dismiss.add_css_class("spy-action");
    actions.append(&fix_note);
    actions.append(&pause);
    actions.append(&dismiss);
    (actions, fix_note, pause, dismiss)
}

fn refresh_ui(core: &Rc<RefCell<PromptCore>>, listbox: &gtk::ListBox, status: &gtk::Label) {
    build_candidate_rows(core, listbox);

    let status_message = core.borrow().status_line().map(str::to_owned);
    if let Some(message) = status_message {
        status.set_label(&message);
        status.set_visible(true);
    } else {
        status.set_visible(false);
    }
}

fn build_ui(app: &Application) {
    let theme = user_config::load_theme_settings().unwrap_or_default();
    let (spy_settings, _) =
        user_config::load_spy_settings().unwrap_or((SpySettings::default(), Default::default()));

    let pal = palette::generate_with_accent(
        theme.foreground,
        theme.background,
        theme.opacity,
        theme.accent,
    );

    install_css(&pal);

    let core = Rc::new(RefCell::new(PromptCore::load_from_environment()));

    let window = ApplicationWindow::builder()
        .application(app)
        .title("harvester-spy-notify-wayland")
        .build();
    window.set_decorated(false);
    window.set_resizable(false);
    window.add_css_class("spy-window");

    if gtk4_layer_shell::is_supported() {
        setup_layer_shell(&window, &spy_settings);
    } else {
        log::warn!("gtk4-layer-shell is not supported in this session; using regular GTK window");
    }

    let revealer = gtk::Revealer::new();
    revealer.set_transition_duration(spy_settings.popup_slide_ms as u32);
    revealer.set_transition_type(match spy_settings.popup_position {
        SpyPopupPosition::BottomRight | SpyPopupPosition::TopRight => {
            gtk::RevealerTransitionType::SlideLeft
        }
        SpyPopupPosition::BottomLeft | SpyPopupPosition::TopLeft => {
            gtk::RevealerTransitionType::SlideRight
        }
    });
    revealer.set_reveal_child(spy_settings.popup_slide_ms == 0);

    let card = gtk::Box::new(Orientation::Vertical, 8);
    card.add_css_class("spy-card");
    card.set_width_request(CARD_WIDTH);

    let header = build_header(&core.borrow().heading_text());
    let search = gtk::Entry::new();
    search.set_placeholder_text(Some("Search tasks…"));
    search.add_css_class("spy-search");

    let listbox = gtk::ListBox::new();
    listbox.add_css_class("spy-list");
    listbox.set_selection_mode(gtk::SelectionMode::Single);
    listbox.set_activate_on_single_click(false);

    let (actions, fix_note, pause, dismiss) = build_action_buttons();

    let status = gtk::Label::new(None);
    status.set_xalign(0.0);
    status.add_css_class("spy-status");

    card.append(&header);
    card.append(&search);
    card.append(&listbox);
    card.append(&actions);
    card.append(&status);

    revealer.set_child(Some(&card));
    window.set_child(Some(&revealer));

    refresh_ui(&core, &listbox, &status);

    {
        let core = Rc::clone(&core);
        let listbox = listbox.clone();
        let status = status.clone();
        search.connect_changed(move |entry| {
            core.borrow_mut().set_search(entry.text().to_string());
            refresh_ui(&core, &listbox, &status);
        });
    }

    {
        let core = Rc::clone(&core);
        listbox.connect_row_selected(move |_list, maybe_row| {
            if let Some(row) = maybe_row {
                let idx = row.index().max(0) as usize;
                core.borrow_mut().select(idx);
            }
        });
    }

    {
        let core = Rc::clone(&core);
        let listbox_for_signal = listbox.clone();
        let listbox_for_refresh = listbox.clone();
        let status = status.clone();
        let window = window.clone();
        listbox_for_signal.connect_row_activated(move |_list, row| {
            let idx = row.index().max(0) as usize;
            let close = {
                let mut core = core.borrow_mut();
                core.select(idx);
                matches!(core.apply_selected(), PromptActionOutcome::Close)
            };
            if close {
                window.close();
            } else {
                refresh_ui(&core, &listbox_for_refresh, &status);
            }
        });
    }

    {
        let core = Rc::clone(&core);
        let listbox = listbox.clone();
        let status = status.clone();
        let window = window.clone();
        fix_note.connect_clicked(move |_| {
            if matches!(core.borrow_mut().fix_note(), PromptActionOutcome::Close) {
                window.close();
            } else {
                refresh_ui(&core, &listbox, &status);
            }
        });
    }

    {
        let core = Rc::clone(&core);
        let listbox = listbox.clone();
        let status = status.clone();
        let window = window.clone();
        pause.connect_clicked(move |_| {
            if matches!(core.borrow_mut().pause_30m(), PromptActionOutcome::Close) {
                window.close();
            } else {
                refresh_ui(&core, &listbox, &status);
            }
        });
    }

    {
        let window = window.clone();
        dismiss.connect_clicked(move |_| {
            window.close();
        });
    }

    {
        let core = Rc::clone(&core);
        let listbox = listbox.clone();
        let status = status.clone();
        let window_for_keys = window.clone();

        let controller = gtk::EventControllerKey::new();
        controller.connect_key_pressed(move |_ctrl, key, _code, _state| match key {
            gdk::Key::Escape => {
                window_for_keys.close();
                glib::Propagation::Stop
            }
            gdk::Key::Up | gdk::Key::KP_Up => {
                core.borrow_mut().move_up();
                refresh_ui(&core, &listbox, &status);
                glib::Propagation::Stop
            }
            gdk::Key::Down | gdk::Key::KP_Down => {
                core.borrow_mut().move_down();
                refresh_ui(&core, &listbox, &status);
                glib::Propagation::Stop
            }
            gdk::Key::Return | gdk::Key::KP_Enter => {
                if matches!(
                    core.borrow_mut().apply_selected(),
                    PromptActionOutcome::Close
                ) {
                    window_for_keys.close();
                } else {
                    refresh_ui(&core, &listbox, &status);
                }
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        });
        window.add_controller(controller);
    }

    if spy_settings.popup_slide_ms > 0 {
        apply_slide_margin_animation(&window, &spy_settings);
    }

    window.present();

    {
        let revealer = revealer.clone();
        let search = search.clone();
        glib::idle_add_local_once(move || {
            revealer.set_reveal_child(true);
            let _ = search.grab_focus();
        });
    }
}

fn setup_layer_shell(window: &ApplicationWindow, spy_settings: &SpySettings) {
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

fn apply_slide_margin_animation(window: &ApplicationWindow, spy_settings: &SpySettings) {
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

fn palette_to_css(palette: &Palette) -> String {
    format!(
        r#".spy-window {{ background-color: transparent; }}
.spy-card {{ background-color: {}; border: 1px solid {}; border-radius: 14px; padding: 12px 14px; }}
.spy-heading {{ color: {}; font-size: 17px; font-weight: 600; }}
.spy-subheading {{ color: {}; font-size: 12px; }}
.spy-search {{ color: {}; background-color: {}; border: 1px solid {}; border-radius: 10px; padding: 8px; font-size: 18px; }}
.spy-list, .spy-list row, .spy-list row:selected, .spy-empty-row {{ border: none; }}
.spy-list row, .spy-empty-row {{ background-color: {}; border-radius: 10px; margin-top: 2px; margin-bottom: 2px; min-height: 44px; padding: 6px 10px; }}
.spy-list row:selected {{ background-color: {}; }}
.spy-row-title {{ color: {}; font-size: 15px; font-weight: 500; }}
.spy-row-subtitle, .spy-empty-label, .spy-status {{ color: {}; font-size: 12px; }}
button.spy-action {{ background-color: {}; color: {}; border: 1px solid {}; border-radius: 8px; padding: 5px 10px; }}
button.spy-action:hover {{ background-color: {}; }}
"#,
        css_color(palette.bg_base),
        css_color(palette.border),
        css_color(palette.fg_primary),
        css_color(palette.fg_dim),
        css_color(palette.fg_primary),
        css_color(palette.bg_input),
        css_color(palette.border),
        css_color(palette.bg_surface),
        css_color(palette.bg_selected),
        css_color(palette.fg_primary),
        css_color(palette.fg_dim),
        css_color(palette.bg_surface),
        css_color(palette.fg_primary),
        css_color(palette.border),
        css_color(palette.bg_selected),
    )
}

fn install_css(palette: &Palette) {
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

fn css_color(c: Color) -> String {
    format!("rgba({}, {}, {}, {:.3})", c.r, c.g, c.b, c.a as f32 / 255.0)
}
