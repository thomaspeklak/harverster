use crate::spy::types::FocusContext;
use crate::spy::{SpyError, SpyResult};
use serde::Deserialize;
use std::process::Command;

#[derive(Debug, Deserialize)]
struct RawWorkspace {
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawActiveWindow {
    #[serde(default)]
    class: String,
    #[serde(default)]
    title: String,
    #[serde(rename = "initialClass")]
    initial_class: Option<String>,
    #[serde(rename = "initialTitle")]
    initial_title: Option<String>,
    pid: Option<i64>,
    workspace: Option<RawWorkspace>,
}

pub fn active_window() -> SpyResult<FocusContext> {
    let output = Command::new("hyprctl")
        .args(["-j", "activewindow"])
        .output()
        .map_err(|err| SpyError::Message(format!("failed to run hyprctl: {err}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(SpyError::Message(format!(
            "hyprctl activewindow failed: {}",
            if stderr.is_empty() {
                output.status.to_string()
            } else {
                stderr
            }
        )));
    }

    let raw: RawActiveWindow = serde_json::from_slice(&output.stdout)?;
    Ok(FocusContext {
        source: "hyprland".to_string(),
        app_class: raw.class,
        app_title: raw.title,
        initial_class: raw.initial_class,
        initial_title: raw.initial_title,
        workspace: raw.workspace.and_then(|w| w.name),
        pid: raw.pid,
    })
}

pub const TERMINAL_APPS: &[&str] = &[
    "kitty",
    "alacritty",
    "wezterm",
    "foot",
    "gnome-terminal",
    "tmux",
];

pub fn is_terminal_app(focus: &FocusContext) -> bool {
    let class = focus.app_class.to_lowercase();
    let title = focus.app_title.to_lowercase();
    TERMINAL_APPS
        .iter()
        .any(|needle| class.contains(needle) || title.contains(needle))
}
