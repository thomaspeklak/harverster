use crate::spy::types::TmuxContext;
use std::process::Command;

pub fn active_tmux_context() -> Option<TmuxContext> {
    let fmt = "#{session_name}\t#{window_name}\t#{pane_title}\t#{pane_current_command}\t#{pane_current_path}";
    let output = Command::new("tmux")
        .args(["display-message", "-p", fmt])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }

    let line = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if line.is_empty() {
        return None;
    }

    let mut parts = line.split('\t');
    let session = parts.next().unwrap_or_default().to_string();
    let window = parts.next().unwrap_or_default().to_string();
    let pane_title = parts.next().unwrap_or_default().to_string();
    let pane_command = parts.next().unwrap_or_default().to_string();
    let pane_path = parts.next().unwrap_or_default().to_string();

    if session.is_empty() && window.is_empty() && pane_title.is_empty() {
        return None;
    }

    Some(TmuxContext {
        session,
        window,
        pane_title,
        pane_command,
        pane_path,
    })
}
