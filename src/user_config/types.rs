use crate::palette::Color;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use thiserror::Error;

pub(super) const APP_DIR: &str = "harvester";
pub(super) const CONFIG_FILE: &str = "config.toml";
pub(super) const DEFAULT_FG: u32 = 0xE4E4E8;
pub(super) const DEFAULT_BG: u32 = 0x1A1A1E;
pub(super) const DEFAULT_OPACITY: f32 = 0.95;

pub(super) const DEFAULT_SPY_POLL_SECONDS: u64 = 2;
pub(super) const DEFAULT_SPY_STABLE_SECONDS: u64 = 120;
pub(super) const DEFAULT_SPY_STICKY_MINUTES: u64 = 10;
pub(super) const DEFAULT_SPY_NOTIFY_COOLDOWN_SECONDS: u64 = 300;
pub(super) const DEFAULT_SPY_LINEAR_CACHE_TTL_HOURS: u64 = 24;
pub(super) const DEFAULT_SPY_SYNC_SECONDS: u64 = 60;
pub(super) const DEFAULT_SPY_NOTIFICATION_MODE: SpyNotificationMode = SpyNotificationMode::Prompt;
pub(super) const DEFAULT_SPY_POPUP_POSITION: SpyPopupPosition = SpyPopupPosition::BottomRight;
pub(super) const DEFAULT_SPY_POPUP_MARGIN_PX: f32 = 24.0;
pub(super) const DEFAULT_SPY_POPUP_SLIDE_MS: u64 = 220;

pub(super) const DEFAULT_CONFIG_TOML: &str = r##"# Harvester UI theme overrides
#
# Colors must be in #RRGGBB format.
# Opacity is between 0.0 and 1.0.

[theme]
foreground = "#E4E4E8"
background = "#1A1A1E"
# accent = "#7C3AED"  # Optional; if omitted, accent is auto-derived
opacity = 0.95

# Spy daemon defaults (Linux/Hyprland MVP)
[spy]
enabled = true
poll_seconds = 2
stable_seconds = 120
sticky_minutes = 10
notify_cooldown_seconds = 300
linear_cache_ttl_hours = 24
sync_seconds = 60
notification_mode = "prompt" # prompt | passive | both | off
popup_position = "bottom-right" # bottom-right | bottom-left | top-right | top-left
popup_margin_px = 24
popup_slide_ms = 220
# ignored_apps = ["slack", "discord"]

# Optional explicit mapping when Linear project names differ from Harvest.
# Keys are Linear project names (or fragments), values are Harvest hints
# matched against project code/name/client.
# [spy.linear_project_map]
# "Platform Productivity" = "INT-PROD"
# "Linear Infra" = "Internal Tooling"
"##;

#[derive(Debug, Clone, Copy)]
pub struct ThemeSettings {
    pub foreground: Color,
    pub background: Color,
    pub accent: Option<Color>,
    pub opacity: f32,
}

impl Default for ThemeSettings {
    fn default() -> Self {
        Self {
            foreground: Color::from_hex(DEFAULT_FG),
            background: Color::from_hex(DEFAULT_BG),
            accent: None,
            opacity: DEFAULT_OPACITY,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct UserConfig {
    #[serde(default)]
    pub theme: ThemeOverrides,
    #[serde(default)]
    pub spy: SpyOverrides,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ThemeOverrides {
    pub foreground: Option<String>,
    pub background: Option<String>,
    pub accent: Option<String>,
    pub opacity: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpyNotificationMode {
    Prompt,
    Passive,
    Both,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpyPopupPosition {
    BottomRight,
    BottomLeft,
    TopRight,
    TopLeft,
}

#[derive(Debug, Clone, Copy)]
pub struct SpySettings {
    pub enabled: bool,
    pub poll_seconds: u64,
    pub stable_seconds: u64,
    pub sticky_minutes: u64,
    pub notify_cooldown_seconds: u64,
    pub linear_cache_ttl_hours: u64,
    pub sync_seconds: u64,
    pub notification_mode: SpyNotificationMode,
    pub popup_position: SpyPopupPosition,
    pub popup_margin_px: f32,
    pub popup_slide_ms: u64,
}

impl Default for SpySettings {
    fn default() -> Self {
        Self {
            enabled: true,
            poll_seconds: DEFAULT_SPY_POLL_SECONDS,
            stable_seconds: DEFAULT_SPY_STABLE_SECONDS,
            sticky_minutes: DEFAULT_SPY_STICKY_MINUTES,
            notify_cooldown_seconds: DEFAULT_SPY_NOTIFY_COOLDOWN_SECONDS,
            linear_cache_ttl_hours: DEFAULT_SPY_LINEAR_CACHE_TTL_HOURS,
            sync_seconds: DEFAULT_SPY_SYNC_SECONDS,
            notification_mode: DEFAULT_SPY_NOTIFICATION_MODE,
            popup_position: DEFAULT_SPY_POPUP_POSITION,
            popup_margin_px: DEFAULT_SPY_POPUP_MARGIN_PX,
            popup_slide_ms: DEFAULT_SPY_POPUP_SLIDE_MS,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct SpyOverrides {
    pub enabled: Option<bool>,
    pub poll_seconds: Option<u64>,
    pub stable_seconds: Option<u64>,
    pub sticky_minutes: Option<u64>,
    pub notify_cooldown_seconds: Option<u64>,
    pub linear_cache_ttl_hours: Option<u64>,
    pub sync_seconds: Option<u64>,
    pub notification_mode: Option<String>,
    pub popup_position: Option<String>,
    pub popup_margin_px: Option<f32>,
    pub popup_slide_ms: Option<u64>,
    #[serde(default)]
    pub ignored_apps: Vec<String>,
    #[serde(default)]
    pub linear_project_map: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default)]
pub struct SpyHints {
    pub ignored_apps: Vec<String>,
    pub linear_project_map: Vec<(String, String)>,
}

#[derive(Debug)]
pub enum InitConfigStatus {
    Created(PathBuf),
    AlreadyExists(PathBuf),
}

#[derive(Error, Debug)]
pub enum UserConfigError {
    #[error("could not resolve user config directory")]
    MissingConfigDir,
    #[error("failed to read config file {path}: {source}")]
    Read {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid TOML in config file {path}: {source}")]
    Parse {
        path: String,
        #[source]
        source: toml::de::Error,
    },
    #[error("failed to write config file {path}: {source}")]
    Write {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid color for `{field}`: `{value}` (expected #RRGGBB)")]
    InvalidColor { field: &'static str, value: String },
    #[error("opacity must be between 0.0 and 1.0 (got {0})")]
    InvalidOpacity(f32),
}
