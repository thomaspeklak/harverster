use eframe::egui;

use crate::app_state::ViewTab;
use crate::{App, history_view};

#[derive(Default)]
struct Keys {
    enter: bool,
    shift_enter: bool,
    ctrl_s: bool,
    ctrl_n: bool,
    esc: bool,
    tab: bool,
    up: bool,
    down: bool,
    page_up: bool,
    page_down: bool,
    home: bool,
    end: bool,
}

pub(crate) fn handle(app: &mut App, ctx: &egui::Context) {
    // Typing on History flips to Search without consuming, so the same-frame
    // char still lands in the TextEdit (which re-focuses every frame).
    if app.tab == ViewTab::History {
        let typed = ctx.input(|i| {
            i.events.iter().any(|e| match e {
                egui::Event::Text(s) => !s.is_empty(),
                egui::Event::Key {
                    key: egui::Key::Backspace,
                    pressed: true,
                    ..
                } => true,
                _ => false,
            })
        });
        if typed {
            app.tab = ViewTab::Search;
            app.action.error = None;
        }
    }

    let is_history = app.tab == ViewTab::History;
    let mut k = Keys::default();
    ctx.input_mut(|i| {
        k.enter = i.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
        k.shift_enter = i.consume_key(egui::Modifiers::SHIFT, egui::Key::Enter);
        k.ctrl_s = i.consume_key(egui::Modifiers::CTRL, egui::Key::S);
        k.ctrl_n = i.consume_key(egui::Modifiers::CTRL, egui::Key::N);
        k.esc = i.consume_key(egui::Modifiers::NONE, egui::Key::Escape);
        k.up = i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp);
        k.down = i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown);
        k.tab = i.consume_key(egui::Modifiers::NONE, egui::Key::Tab);
        // PgUp/PgDn/Home/End only matter on History; on Search the TextEdit should keep them.
        if is_history {
            k.page_up = i.consume_key(egui::Modifiers::NONE, egui::Key::PageUp);
            k.page_down = i.consume_key(egui::Modifiers::NONE, egui::Key::PageDown);
            k.home = i.consume_key(egui::Modifiers::NONE, egui::Key::Home);
            k.end = i.consume_key(egui::Modifiers::NONE, egui::Key::End);
        }
    });

    if k.tab {
        app.toggle_tab();
    }
    if k.ctrl_n {
        app.enter_note_mode();
    }

    let in_note_mode = app.search.note_prompt.is_some();
    if k.esc {
        if app.search.staged.is_some() {
            app.cancel_staged();
        } else if in_note_mode {
            app.exit_note_mode();
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
    if k.ctrl_s && !in_note_mode {
        app.stop_timer();
    }

    match app.tab {
        ViewTab::Search => dispatch_search(app, &k),
        ViewTab::History => dispatch_history(app, &k),
    }
}

fn dispatch_search(app: &mut App, k: &Keys) {
    if k.up && !app.search.filtered.is_empty() {
        app.search.sel = if app.search.sel == 0 {
            app.search.filtered.len() - 1
        } else {
            app.search.sel - 1
        };
    }
    if k.down && !app.search.filtered.is_empty() {
        app.search.sel = (app.search.sel + 1) % app.search.filtered.len();
    }
    if k.shift_enter {
        app.start_timer_any(true);
    } else if k.enter {
        app.start_timer_any(false);
    }
}

fn dispatch_history(app: &mut App, k: &Keys) {
    let n = app.history.entry_count;
    if n == 0 {
        return;
    }
    let visible = history_view::visible_rows().max(1);
    let mut sel = app.history.sel;
    let mut moved = false;
    if k.up {
        sel = sel.saturating_sub(1);
        moved = true;
    }
    if k.down {
        sel = (sel + 1).min(n - 1);
        moved = true;
    }
    if k.page_up {
        sel = sel.saturating_sub(visible);
        moved = true;
    }
    if k.page_down {
        sel = (sel + visible).min(n - 1);
        moved = true;
    }
    if k.home {
        sel = 0;
        moved = true;
    }
    if k.end {
        sel = n - 1;
        moved = true;
    }
    if moved && sel != app.history.sel {
        app.history.sel = sel;
        app.history.needs_ensure_visible = true;
        app.refresh_sel_row_y();
    }
    if k.enter {
        app.start_timer_from_history(app.history.sel);
    }
    if k.shift_enter {
        app.stage_timer_from_history(app.history.sel);
    }
}
