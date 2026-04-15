use crate::palette::Color;
use serde::Deserialize;
use std::fs;
use std::path::PathBuf;
use thiserror::Error;

const APP_DIR: &str = "harvester";
const CONFIG_FILE: &str = "config.toml";
const DEFAULT_FG: u32 = 0xE4E4E8;
const DEFAULT_BG: u32 = 0x1A1A1E;
const DEFAULT_OPACITY: f32 = 0.95;

const DEFAULT_CONFIG_TOML: &str = r##"# Harvester UI theme overrides
#
# Colors must be in #RRGGBB format.
# Opacity is between 0.0 and 1.0.

[theme]
foreground = "#E4E4E8"
background = "#1A1A1E"
# accent = "#7C3AED"  # Optional; if omitted, accent is auto-derived
opacity = 0.95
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
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ThemeOverrides {
    pub foreground: Option<String>,
    pub background: Option<String>,
    pub accent: Option<String>,
    pub opacity: Option<f32>,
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
    let path = config_path()?;
    if !path.exists() {
        return Ok(ThemeSettings::default());
    }

    let raw = fs::read_to_string(&path).map_err(|source| UserConfigError::Read {
        path: path.display().to_string(),
        source,
    })?;
    let cfg: UserConfig = toml::from_str(&raw).map_err(|source| UserConfigError::Parse {
        path: path.display().to_string(),
        source,
    })?;

    ThemeSettings::from_overrides(&cfg.theme)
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
}
