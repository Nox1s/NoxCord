use directories::ProjectDirs;
use noxcord_model::Snowflake;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("unable to determine platform configuration directory")]
    NoProjectDirs,
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("toml parse error: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("toml serialize error: {0}")]
    Serialize(#[from] toml::ser::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ThemeName {
    #[default]
    NoxDark,
    Midnight,
    Light,
}

impl ThemeName {
    pub const ALL: [ThemeName; 3] = [ThemeName::NoxDark, ThemeName::Midnight, ThemeName::Light];

    pub const fn label(self) -> &'static str {
        match self {
            Self::NoxDark => "NoxDark",
            Self::Midnight => "Midnight",
            Self::Light => "Light",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ProxyConfig {
    #[serde(default)]
    pub enabled: bool,
    /// Proxy URL, e.g. `http://127.0.0.1:8080` or `socks5://127.0.0.1:1080`.
    #[serde(default)]
    pub url: String,
}

impl ProxyConfig {
    pub fn active_url(&self) -> Option<&str> {
        if self.enabled && !self.url.trim().is_empty() {
            Some(self.url.trim())
        } else {
            None
        }
    }
}

/// Application settings stored in TOML.
/// Never contains the authentication token!
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub theme: ThemeName,
    #[serde(default = "default_font_scale")]
    pub font_scale: f32,
    #[serde(default)]
    pub proxy: ProxyConfig,
    #[serde(default)]
    pub last_guild_id: Option<Snowflake>,
    #[serde(default)]
    pub last_channel_id: Option<Snowflake>,
    #[serde(default = "default_show_member_list")]
    pub show_member_list: bool,
    #[serde(default = "default_api_url")]
    pub api_base_url: String,
    #[serde(default = "default_gateway_url")]
    pub gateway_url: String,
}

fn default_font_scale() -> f32 {
    1.0
}

fn default_show_member_list() -> bool {
    true
}

fn default_api_url() -> String {
    "https://discord.com/api/v10".to_string()
}

fn default_gateway_url() -> String {
    "wss://gateway.discord.gg/?v=10&encoding=json&compress=zlib-stream".to_string()
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: ThemeName::default(),
            font_scale: default_font_scale(),
            proxy: ProxyConfig::default(),
            last_guild_id: None,
            last_channel_id: None,
            show_member_list: default_show_member_list(),
            api_base_url: default_api_url(),
            gateway_url: default_gateway_url(),
        }
    }
}

impl AppConfig {
    pub fn default_config_path() -> Result<PathBuf, ConfigError> {
        let dirs =
            ProjectDirs::from("ru", "Nox1s", "NoxCord").ok_or(ConfigError::NoProjectDirs)?;
        Ok(dirs.config_dir().join("config.toml"))
    }

    pub fn default_cache_dir() -> Result<PathBuf, ConfigError> {
        let dirs =
            ProjectDirs::from("ru", "Nox1s", "NoxCord").ok_or(ConfigError::NoProjectDirs)?;
        Ok(dirs.cache_dir().to_path_buf())
    }

    pub fn load_default() -> Result<Self, ConfigError> {
        let path = Self::default_config_path()?;
        Self::load_from_path(&path)
    }

    pub fn save_default(&self) -> Result<(), ConfigError> {
        let path = Self::default_config_path()?;
        self.save_to_path(&path)
    }

    pub fn load_from_path(path: &Path) -> Result<Self, ConfigError> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path)?;
        let cfg = toml::from_str(&raw)?;
        Ok(cfg)
    }

    pub fn save_to_path(&self, path: &Path) -> Result<(), ConfigError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let raw = toml::to_string_pretty(self)?;
        fs::write(path, raw)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn config_roundtrip_toml() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("config.toml");

        let cfg = AppConfig {
            theme: ThemeName::Midnight,
            font_scale: 1.15,
            proxy: ProxyConfig {
                enabled: true,
                url: "socks5://127.0.0.1:1080".to_string(),
            },
            last_guild_id: Some(Snowflake::new(42)),
            last_channel_id: Some(Snowflake::new(99)),
            show_member_list: false,
            ..AppConfig::default()
        };

        cfg.save_to_path(&path).expect("save config");
        let loaded = AppConfig::load_from_path(&path).expect("load config");
        assert_eq!(cfg, loaded);
    }

    #[test]
    fn config_returns_default_when_missing() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("missing.toml");
        let loaded = AppConfig::load_from_path(&path).expect("load missing");
        assert_eq!(loaded, AppConfig::default());
    }
}
