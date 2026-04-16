use crate::palette::Color;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use thiserror::Error;

const APP_DIR: &str = "harvester";
const CONFIG_FILE: &str = "config.toml";
const DEFAULT_FG: u32 = 0xE4E4E8;
const DEFAULT_BG: u32 = 0x1A1A1E;
const DEFAULT_OPACITY: f32 = 0.95;

const DEFAULT_SPY_POLL_SECONDS: u64 = 2;
const DEFAULT_SPY_STABLE_SECONDS: u64 = 120;
const DEFAULT_SPY_STICKY_MINUTES: u64 = 10;
const DEFAULT_SPY_NOTIFY_COOLDOWN_SECONDS: u64 = 300;
const DEFAULT_SPY_LINEAR_CACHE_TTL_HOURS: u64 = 24;
const DEFAULT_SPY_SYNC_SECONDS: u64 = 60;
const DEFAULT_SPY_NOTIFICATION_MODE: SpyNotificationMode = SpyNotificationMode::Prompt;
const DEFAULT_SPY_POPUP_POSITION: SpyPopupPosition = SpyPopupPosition::BottomRight;
const DEFAULT_SPY_POPUP_MARGIN_PX: f32 = 24.0;
const DEFAULT_SPY_POPUP_SLIDE_MS: u64 = 220;

const DEFAULT_CONFIG_TOML: &str = r##"# Harvester UI theme overrides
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

pub fn config_path() -> Result<PathBuf, UserConfigError> {
    dirs::config_dir()
        .map(|base| base.join(APP_DIR).join(CONFIG_FILE))
        .ok_or(UserConfigError::MissingConfigDir)
}

pub fn init_user_config() -> Result<InitConfigStatus, UserConfigError> {
    let path = config_path()?;
    if path.exists() {
        return Ok(InitConfigStatus::AlreadyExists(path));
    }

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| UserConfigError::Write {
            path: parent.display().to_string(),
            source,
        })?;
    }

    fs::write(&path, DEFAULT_CONFIG_TOML).map_err(|source| UserConfigError::Write {
        path: path.display().to_string(),
        source,
    })?;

    Ok(InitConfigStatus::Created(path))
}

pub fn load_theme_settings() -> Result<ThemeSettings, UserConfigError> {
    let cfg = load_user_config()?;
    ThemeSettings::from_overrides(&cfg.theme)
}

pub fn load_spy_settings() -> Result<(SpySettings, SpyHints), UserConfigError> {
    let cfg = load_user_config()?;
    let ignored_apps = cfg
        .spy
        .ignored_apps
        .iter()
        .map(|item| item.trim().to_lowercase())
        .filter(|item| !item.is_empty())
        .collect();

    let linear_project_map = cfg
        .spy
        .linear_project_map
        .iter()
        .map(|(linear_name, harvest_hint)| {
            (
                linear_name.trim().to_lowercase(),
                harvest_hint.trim().to_lowercase(),
            )
        })
        .filter(|(linear_name, harvest_hint)| !linear_name.is_empty() && !harvest_hint.is_empty())
        .collect();

    Ok((
        SpySettings::from_overrides(&cfg.spy),
        SpyHints {
            ignored_apps,
            linear_project_map,
        },
    ))
}

fn load_user_config() -> Result<UserConfig, UserConfigError> {
    let path = config_path()?;
    if !path.exists() {
        return Ok(UserConfig::default());
    }

    let raw = fs::read_to_string(&path).map_err(|source| UserConfigError::Read {
        path: path.display().to_string(),
        source,
    })?;

    toml::from_str(&raw).map_err(|source| UserConfigError::Parse {
        path: path.display().to_string(),
        source,
    })
}

impl ThemeSettings {
    fn from_overrides(overrides: &ThemeOverrides) -> Result<Self, UserConfigError> {
        let defaults = Self::default();

        let foreground = match overrides.foreground.as_deref() {
            Some(raw) => parse_color(raw, "theme.foreground")?,
            None => defaults.foreground,
        };
        let background = match overrides.background.as_deref() {
            Some(raw) => parse_color(raw, "theme.background")?,
            None => defaults.background,
        };
        let accent = match overrides.accent.as_deref() {
            Some(raw) if !raw.trim().is_empty() => Some(parse_color(raw, "theme.accent")?),
            _ => None,
        };
        let opacity = match overrides.opacity {
            Some(value) => {
                if !(0.0..=1.0).contains(&value) {
                    return Err(UserConfigError::InvalidOpacity(value));
                }
                value
            }
            None => defaults.opacity,
        };

        Ok(Self {
            foreground,
            background,
            accent,
            opacity,
        })
    }
}

impl SpySettings {
    fn from_overrides(overrides: &SpyOverrides) -> Self {
        let defaults = Self::default();
        Self {
            enabled: overrides.enabled.unwrap_or(defaults.enabled),
            poll_seconds: overrides
                .poll_seconds
                .unwrap_or(defaults.poll_seconds)
                .max(1),
            stable_seconds: overrides
                .stable_seconds
                .unwrap_or(defaults.stable_seconds)
                .max(30),
            sticky_minutes: overrides
                .sticky_minutes
                .unwrap_or(defaults.sticky_minutes)
                .max(1),
            notify_cooldown_seconds: overrides
                .notify_cooldown_seconds
                .unwrap_or(defaults.notify_cooldown_seconds)
                .max(10),
            linear_cache_ttl_hours: overrides
                .linear_cache_ttl_hours
                .unwrap_or(defaults.linear_cache_ttl_hours)
                .max(1),
            sync_seconds: overrides
                .sync_seconds
                .unwrap_or(defaults.sync_seconds)
                .max(10),
            notification_mode: parse_notification_mode(
                overrides.notification_mode.as_deref(),
                defaults.notification_mode,
            ),
            popup_position: parse_popup_position(
                overrides.popup_position.as_deref(),
                defaults.popup_position,
            ),
            popup_margin_px: overrides
                .popup_margin_px
                .unwrap_or(defaults.popup_margin_px)
                .clamp(0.0, 200.0),
            popup_slide_ms: overrides
                .popup_slide_ms
                .unwrap_or(defaults.popup_slide_ms)
                .clamp(0, 2_000),
        }
    }
}

fn parse_notification_mode(
    raw: Option<&str>,
    fallback: SpyNotificationMode,
) -> SpyNotificationMode {
    let Some(raw) = raw else {
        return fallback;
    };

    match raw.trim().to_lowercase().as_str() {
        "prompt" => SpyNotificationMode::Prompt,
        "passive" => SpyNotificationMode::Passive,
        "both" => SpyNotificationMode::Both,
        "off" => SpyNotificationMode::Off,
        _ => fallback,
    }
}

fn parse_popup_position(raw: Option<&str>, fallback: SpyPopupPosition) -> SpyPopupPosition {
    let Some(raw) = raw else {
        return fallback;
    };

    match raw.trim().to_lowercase().as_str() {
        "bottom-right" | "bottom_right" | "br" => SpyPopupPosition::BottomRight,
        "bottom-left" | "bottom_left" | "bl" => SpyPopupPosition::BottomLeft,
        "top-right" | "top_right" | "tr" => SpyPopupPosition::TopRight,
        "top-left" | "top_left" | "tl" => SpyPopupPosition::TopLeft,
        _ => fallback,
    }
}

fn parse_color(raw: &str, field: &'static str) -> Result<Color, UserConfigError> {
    let cleaned = raw.trim();
    let hex = cleaned.strip_prefix('#').unwrap_or(cleaned);
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(UserConfigError::InvalidColor {
            field,
            value: raw.to_string(),
        });
    }

    let value = u32::from_str_radix(hex, 16).map_err(|_| UserConfigError::InvalidColor {
        field,
        value: raw.to_string(),
    })?;

    Ok(Color::from_hex(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_with_hash() {
        let c = parse_color("#A1B2C3", "theme.foreground").unwrap();
        assert_eq!(c, Color::new(0xA1, 0xB2, 0xC3));
    }

    #[test]
    fn rejects_invalid_hex() {
        let err = parse_color("#XYZ", "theme.foreground").unwrap_err();
        assert!(matches!(err, UserConfigError::InvalidColor { .. }));
    }

    #[test]
    fn override_supports_fixed_accent() {
        let settings = ThemeSettings::from_overrides(&ThemeOverrides {
            foreground: Some("#000000".into()),
            background: Some("#ffffff".into()),
            accent: Some("#3366FF".into()),
            opacity: Some(0.9),
        })
        .unwrap();

        assert_eq!(settings.foreground, Color::new(0x00, 0x00, 0x00));
        assert_eq!(settings.background, Color::new(0xFF, 0xFF, 0xFF));
        assert_eq!(settings.accent, Some(Color::new(0x33, 0x66, 0xFF)));
        assert!((settings.opacity - 0.9).abs() < 1e-6);
    }

    #[test]
    fn rejects_out_of_bounds_opacity() {
        let err = ThemeSettings::from_overrides(&ThemeOverrides {
            opacity: Some(1.2),
            ..ThemeOverrides::default()
        })
        .unwrap_err();

        assert!(matches!(err, UserConfigError::InvalidOpacity(1.2)));
    }

    #[test]
    fn spy_overrides_apply_bounds() {
        let settings = SpySettings::from_overrides(&SpyOverrides {
            poll_seconds: Some(0),
            stable_seconds: Some(12),
            sticky_minutes: Some(0),
            notify_cooldown_seconds: Some(0),
            linear_cache_ttl_hours: Some(0),
            sync_seconds: Some(0),
            notification_mode: Some("both".into()),
            popup_position: Some("top-left".into()),
            popup_margin_px: Some(999.0),
            popup_slide_ms: Some(9_999),
            ..SpyOverrides::default()
        });

        assert_eq!(settings.poll_seconds, 1);
        assert_eq!(settings.stable_seconds, 30);
        assert_eq!(settings.sticky_minutes, 1);
        assert_eq!(settings.notify_cooldown_seconds, 10);
        assert_eq!(settings.linear_cache_ttl_hours, 1);
        assert_eq!(settings.sync_seconds, 10);
        assert_eq!(settings.notification_mode, SpyNotificationMode::Both);
        assert_eq!(settings.popup_position, SpyPopupPosition::TopLeft);
        assert_eq!(settings.popup_margin_px, 200.0);
        assert_eq!(settings.popup_slide_ms, 2_000);
    }

    #[test]
    fn invalid_notification_mode_falls_back() {
        let defaults = SpySettings::default();
        let settings = SpySettings::from_overrides(&SpyOverrides {
            notification_mode: Some("nope".into()),
            ..SpyOverrides::default()
        });
        assert_eq!(settings.notification_mode, defaults.notification_mode);
    }

    #[test]
    fn invalid_popup_position_falls_back() {
        let defaults = SpySettings::default();
        let settings = SpySettings::from_overrides(&SpyOverrides {
            popup_position: Some("somewhere".into()),
            ..SpyOverrides::default()
        });
        assert_eq!(settings.popup_position, defaults.popup_position);
    }

    #[test]
    fn load_spy_settings_normalizes_linear_project_map() {
        let cfg = UserConfig {
            spy: SpyOverrides {
                ignored_apps: vec![" Slack ".into()],
                linear_project_map: BTreeMap::from([
                    (" Platform Productivity ".into(), " INT-PROD ".into()),
                    ("".into(), "ignored".into()),
                ]),
                ..SpyOverrides::default()
            },
            ..UserConfig::default()
        };

        let hints = SpyHints {
            ignored_apps: cfg
                .spy
                .ignored_apps
                .iter()
                .map(|item| item.trim().to_lowercase())
                .filter(|item| !item.is_empty())
                .collect(),
            linear_project_map: cfg
                .spy
                .linear_project_map
                .iter()
                .map(|(linear_name, harvest_hint)| {
                    (
                        linear_name.trim().to_lowercase(),
                        harvest_hint.trim().to_lowercase(),
                    )
                })
                .filter(|(linear_name, harvest_hint)| {
                    !linear_name.is_empty() && !harvest_hint.is_empty()
                })
                .collect(),
        };

        assert_eq!(hints.ignored_apps, vec!["slack"]);
        assert_eq!(
            hints.linear_project_map,
            vec![("platform productivity".into(), "int-prod".into())]
        );
    }
}
