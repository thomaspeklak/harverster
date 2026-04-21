mod css;
mod layer;
mod note_mode;

use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;
use gtk::{Application, ApplicationWindow, Orientation};
use harvester::palette;
use harvester::spy::prompt_core::{self, PromptActionOutcome, PromptCore};
use harvester::user_config::{self, SpyPopupPosition, SpySettings};
use layer::CARD_WIDTH;
use note_mode::NoteMode;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const NOTEPAD_SVG: &[u8] = include_bytes!("../../../assets/icons/phosphor-notepad.svg");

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

fn notepad_image() -> gtk::Image {
    let bytes = glib::Bytes::from_static(NOTEPAD_SVG);
    match gdk::Texture::from_bytes(&bytes) {
        Ok(texture) => {
            let image = gtk::Image::from_paintable(Some(&texture));
            image.set_pixel_size(16);
            image
        }
        Err(err) => {
            log::warn!("failed to decode phosphor-notepad.svg: {err}; using fallback icon");
            let image = gtk::Image::from_icon_name("document-edit-symbolic");
            image.set_pixel_size(16);
            image
        }
    }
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

fn build_candidate_rows(core: &Rc<RefCell<PromptCore>>, listbox: &gtk::ListBox) {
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

struct ActionsRow {
    container: gtk::Box,
    fix_note: gtk::Button,
    pause: gtk::Button,
    dismiss: gtk::Button,
    note_btn: gtk::Button,
}

fn build_action_buttons() -> ActionsRow {
    let container = gtk::Box::new(Orientation::Horizontal, 8);
    let note_btn = gtk::Button::new();
    note_btn.set_child(Some(&notepad_image()));
    note_btn.set_tooltip_text(Some("Add note before starting (Ctrl+N)"));
    note_btn.add_css_class("spy-action");
    note_btn.add_css_class("spy-icon-btn");

    let fix_note = gtk::Button::with_label("Fix note");
    let pause = gtk::Button::with_label("Pause 30m");
    let dismiss = gtk::Button::with_label("Dismiss");
    fix_note.add_css_class("spy-action");
    pause.add_css_class("spy-action");
    dismiss.add_css_class("spy-action");

    container.append(&note_btn);
    container.append(&fix_note);
    container.append(&pause);
    container.append(&dismiss);

    ActionsRow {
        container,
        fix_note,
        pause,
        dismiss,
        note_btn,
    }
}

struct NoteRow {
    container: gtk::Box,
    entry: gtk::Entry,
}

fn build_note_row() -> NoteRow {
    let container = gtk::Box::new(Orientation::Horizontal, 8);
    container.add_css_class("spy-note-row");
    container.set_visible(false);

    let icon = notepad_image();
    icon.set_pixel_size(18);

    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("Note (Enter to start · Esc to cancel)"));
    entry.add_css_class("spy-note-entry");
    entry.set_hexpand(true);

    container.append(&icon);
    container.append(&entry);

    NoteRow { container, entry }
}

pub(crate) fn refresh_ui(
    core: &Rc<RefCell<PromptCore>>,
    listbox: &gtk::ListBox,
    status: &gtk::Label,
) {
    build_candidate_rows(core, listbox);

    let status_message = core.borrow().status_line().map(str::to_owned);
    if let Some(message) = status_message {
        status.set_label(&message);
        status.set_visible(true);
    } else {
        status.set_visible(false);
    }
}

pub(crate) fn flash_status(status: &gtk::Label, message: &str) {
    status.set_label(message);
    status.set_visible(true);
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

    css::install_css(&pal);

    let core = Rc::new(RefCell::new(PromptCore::load_from_environment()));

    let window = ApplicationWindow::builder()
        .application(app)
        .title("harvester-spy-notify-wayland")
        .build();
    window.set_decorated(false);
    window.set_resizable(false);
    window.add_css_class("spy-window");

    if gtk4_layer_shell::is_supported() {
        layer::setup_layer_shell(&window, &spy_settings);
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

    let actions_row = build_action_buttons();
    let note_row = build_note_row();

    let status = gtk::Label::new(None);
    status.set_xalign(0.0);
    status.add_css_class("spy-status");

    card.append(&header);
    card.append(&search);
    card.append(&listbox);
    card.append(&actions_row.container);
    card.append(&note_row.container);
    card.append(&status);

    revealer.set_child(Some(&card));
    window.set_child(Some(&revealer));

    refresh_ui(&core, &listbox, &status);

    let note = NoteMode {
        active: Rc::new(Cell::new(false)),
        actions_row: actions_row.container.clone(),
        note_row: note_row.container.clone(),
        note_entry: note_row.entry.clone(),
        search: search.clone(),
    };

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
        let note = note.clone();
        listbox_for_signal.connect_row_activated(move |_list, row| {
            if note.is_active() {
                return;
            }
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
        actions_row.fix_note.connect_clicked(move |_| {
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
        actions_row.pause.connect_clicked(move |_| {
            if matches!(core.borrow_mut().pause_30m(), PromptActionOutcome::Close) {
                window.close();
            } else {
                refresh_ui(&core, &listbox, &status);
            }
        });
    }

    {
        let window = window.clone();
        actions_row.dismiss.connect_clicked(move |_| {
            window.close();
        });
    }

    {
        let core = Rc::clone(&core);
        let note = note.clone();
        let status = status.clone();
        actions_row.note_btn.connect_clicked(move |_| {
            note.request(&core, &status);
        });
    }

    {
        let core = Rc::clone(&core);
        let note = note.clone();
        let listbox = listbox.clone();
        let status = status.clone();
        let window = window.clone();
        note_row.entry.connect_activate(move |_| {
            note.submit(&core, &listbox, &status, &window);
        });
    }

    {
        let core = Rc::clone(&core);
        let listbox = listbox.clone();
        let status = status.clone();
        let window_for_keys = window.clone();
        let note = note.clone();

        let controller = gtk::EventControllerKey::new();
        controller.connect_key_pressed(move |_ctrl, key, _code, state| {
            let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);

            if ctrl && matches!(key, gdk::Key::n | gdk::Key::N) {
                note.request(&core, &status);
                return glib::Propagation::Stop;
            }

            if note.is_active() {
                return match key {
                    gdk::Key::Escape => {
                        note.exit();
                        glib::Propagation::Stop
                    }
                    _ => glib::Propagation::Proceed,
                };
            }

            match key {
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
            }
        });
        window.add_controller(controller);
    }

    if spy_settings.popup_slide_ms > 0 {
        layer::apply_slide_margin_animation(&window, &spy_settings);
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
