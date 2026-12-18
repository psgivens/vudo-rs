use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use serde::Deserialize;

use crate::exceptions::{Result, VudoError};

#[derive(Debug, Deserialize, Clone)]
pub struct Config {
    #[serde(default)]
    pub global: GlobalConfig,
    #[serde(default)]
    pub tools: HashMap<String, ToolConfig>,
}

#[derive(Debug, Deserialize, Clone, Default)]
pub struct GlobalConfig {
    pub vault_user: Option<String>,
    pub vault_addr: Option<String>,
    #[serde(default = "default_env")]
    pub default_env: String,
    /// Enable secure mode by default (LD_PRELOAD interception)
    #[serde(default)]
    pub secure_mode: Option<bool>,
}

fn default_env() -> String {
    "prod".to_string()
}

#[derive(Debug, Deserialize, Clone)]
pub struct ToolConfig {
    pub vault_path: String,
    pub vault_field: Option<String>,
    pub env_var: Option<String>,
    #[allow(dead_code)]
    pub description: Option<String>,
    pub fields: Option<Vec<FieldConfig>>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct FieldConfig {
    pub vault_field: String,
    pub env_var: String,
}

pub fn load_config() -> Result<Config> {
    let config_path = get_config_path();

    if !config_path.exists() {
        return Ok(Config {
            global: GlobalConfig::default(),
            tools: HashMap::new(),
        });
    }

    let content = fs::read_to_string(&config_path).map_err(|e| {
        VudoError::ConfigError(format!("Failed to read config file: {}", e))
    })?;

    let config: Config = toml::from_str(&content).map_err(|e| {
        VudoError::ConfigError(format!("Invalid TOML in config file: {}", e))
    })?;

    validate_config(&config)?;

    Ok(config)
}

pub fn get_config_path() -> PathBuf {
    let config_dir = dirs::config_dir()
        .expect("Failed to determine config directory")
        .join("vudo");

    config_dir.join("config.toml")
}

fn validate_config(config: &Config) -> Result<()> {
    for (tool_name, tool_config) in &config.tools {
        let has_vault_field = tool_config.vault_field.is_some();
        let has_fields = tool_config.fields.is_some();

        if !has_vault_field && !has_fields {
            return Err(VudoError::ConfigError(format!(
                "Tool '{}' must have 'vault_field' or 'fields'",
                tool_name
            )));
        }

        if has_vault_field && tool_config.env_var.is_none() {
            return Err(VudoError::ConfigError(format!(
                "Tool '{}' with 'vault_field' must also have 'env_var'",
                tool_name
            )));
        }
    }

    Ok(())
}

pub fn resolve_templates(
    config: &Config,
    username: &str,
    env: &str,
) -> Result<Config> {
    let mut resolved = config.clone();

    for tool_config in resolved.tools.values_mut() {
        tool_config.vault_path = tool_config
            .vault_path
            .replace("{username}", username)
            .replace("{env}", env);
    }

    Ok(resolved)
}

pub fn get_tool_config(tool: &str, config: &Config) -> ToolConfig {
    if let Some(tool_config) = config.tools.get(tool) {
        return tool_config.clone();
    }

    let username = get_username(&config.global);
    let env = &config.global.default_env;

    ToolConfig {
        vault_path: format!("kv/private/{}/{}/{}", username, tool, env),
        vault_field: Some("token".to_string()),
        env_var: Some(format!("{}_TOKEN", tool.to_uppercase())),
        description: Some(format!("{} (default pattern)", tool)),
        fields: None,
    }
}

pub fn get_username(global_config: &GlobalConfig) -> String {
    if let Some(ref user) = global_config.vault_user {
        return user.clone();
    }

    std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .or_else(|_| std::env::var("LOGNAME"))
        .unwrap_or_else(|_| {
            eprintln!("❌ Cannot determine username");
            eprintln!("   Set 'vault_user' in ~/.config/vudo/config.toml");
            std::process::exit(2);
        })
}
