// SPDX-License-Identifier: GPL-3.0-only

//! Typed failures while loading `config.yml`.

#[derive(Debug)]
pub enum ConfigError {
    Io(std::io::Error),
    Parse(serde_norway::Error),
    Semantic(String),
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConfigError::Io(e) => write!(f, "IO error loading config: {e}"),
            ConfigError::Parse(e) => write!(f, "YAML parse error: {e}"),
            ConfigError::Semantic(s) => write!(f, "Config error: {s}"),
        }
    }
}

impl std::error::Error for ConfigError {}

impl From<std::io::Error> for ConfigError {
    fn from(e: std::io::Error) -> Self {
        ConfigError::Io(e)
    }
}

impl From<serde_norway::Error> for ConfigError {
    fn from(e: serde_norway::Error) -> Self {
        ConfigError::Parse(e)
    }
}
