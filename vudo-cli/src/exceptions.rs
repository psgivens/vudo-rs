use thiserror::Error;

#[derive(Error, Debug)]
pub enum VudoError {
    #[error("Configuration error: {0}")]
    ConfigError(String),

    #[error("Vault error: {0}")]
    VaultError(String),

    #[error("Secret not found at path '{path}' (field: {field})")]
    SecretNotFoundError { path: String, field: String },

    #[error("Tool '{tool}' not found in PATH")]
    ToolNotFoundError { tool: String },

    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),

    #[error("TOML parse error: {0}")]
    TomlError(#[from] toml::de::Error),
}

pub type Result<T> = std::result::Result<T, VudoError>;
