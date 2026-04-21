use crate::{flash_status, refresh_ui};
use gtk::ApplicationWindow;
use gtk::prelude::*;
use harvester::spy::prompt_core::{PromptActionOutcome, PromptCore};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// State + widget handles for the Ctrl+N note-prompt flow.
///
/// A `NoteMode` groups the GTK widgets that swap in/out together when the
/// user enters or leaves note mode. Grouping keeps `main.rs` signal handlers
/// concise and avoids threading a dozen clones through each closure.
#[derive(Clone)]
pub(crate) struct NoteMode {
    pub active: Rc<Cell<bool>>,
    pub actions_row: gtk::Box,
    pub note_row: gtk::Box,
    pub note_entry: gtk::Entry,
    pub search: gtk::Entry,
}

impl NoteMode {
    pub fn is_active(&self) -> bool {
        self.active.get()
    }

    fn enter(&self) {
        self.active.set(true);
        self.actions_row.set_visible(false);
        self.note_row.set_visible(true);
        self.note_entry.set_text("");
        let _ = self.note_entry.grab_focus();
    }

    pub fn exit(&self) {
        self.active.set(false);
        self.note_row.set_visible(false);
        self.actions_row.set_visible(true);
        self.note_entry.set_text("");
        let _ = self.search.grab_focus();
    }

    /// User pressed Ctrl+N (or clicked the notepad icon). Either enters
    /// note mode or flashes a status message if there's nothing selected.
    pub fn request(&self, core: &Rc<RefCell<PromptCore>>, status: &gtk::Label) {
        if self.is_active() {
            return;
        }
        if core.borrow().visible_candidates().is_empty() {
            flash_status(status, "Select a task first");
            return;
        }
        self.enter();
    }

    /// User submitted the note (Enter in the note entry). Closes the window
    /// on success; otherwise refreshes the list + status.
    pub fn submit(
        &self,
        core: &Rc<RefCell<PromptCore>>,
        listbox: &gtk::ListBox,
        status: &gtk::Label,
        window: &ApplicationWindow,
    ) {
        let raw = self.note_entry.text().to_string();
        let trimmed = raw.trim();
        let note_opt = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        };
        let close = matches!(
            core.borrow_mut().apply_selected_with_note(note_opt),
            PromptActionOutcome::Close
        );
        if close {
            window.close();
        } else {
            refresh_ui(core, listbox, status);
        }
    }
}
