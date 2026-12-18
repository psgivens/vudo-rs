use std::collections::HashMap;
use std::process::{Command, Stdio};

use crate::config::ToolConfig;
use crate::exceptions::{Result, VudoError};

pub fn check_vault_installed() -> bool {
    which::which("vault").is_ok()
}

pub fn fetch_secret(
    vault_path: &str,
    field: &str,
    vault_addr: Option<&str>,
) -> Result<String> {
    if !check_vault_installed() {
        return Err(VudoError::VaultError(
            "Vault CLI not found in PATH".to_string(),
        ));
    }

    let mut cmd = Command::new("vault");
    cmd.arg("kv")
        .arg("get")
        .arg(format!("-field={}", field))
        .arg(vault_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    if let Some(addr) = vault_addr {
        cmd.env("VAULT_ADDR", addr);
    }

    let output = cmd.output().map_err(|e| {
        VudoError::VaultError(format!("Failed to execute vault command: {}", e))
    })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stderr_lower = stderr.to_lowercase();

        if stderr_lower.contains("dial tcp")
            || stderr_lower.contains("lookup")
            || stderr_lower.contains("connection refused")
        {
            return Err(VudoError::VaultError(format!(
                "Cannot connect to Vault server. Check network connectivity.\n   {}",
                stderr.trim()
            )));
        } else if stderr_lower.contains("permission denied")
            || (stderr_lower.contains("token") && stderr_lower.contains("expired"))
        {
            return Err(VudoError::VaultError(
                "Vault authentication expired. Run: vault login".to_string(),
            ));
        } else if stderr_lower.contains("not found")
            || stderr_lower.contains("no value found")
        {
            return Err(VudoError::SecretNotFoundError {
                path: vault_path.to_string(),
                field: field.to_string(),
            });
        } else {
            return Err(VudoError::VaultError(format!(
                "Vault error: {}",
                stderr.trim()
            )));
        }
    }

    let secret = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Ok(secret)
}

pub fn fetch_tool_secrets(
    tool_config: &ToolConfig,
    vault_addr: Option<&str>,
) -> Result<HashMap<String, String>> {
    let mut env_vars = HashMap::new();
    let vault_path = &tool_config.vault_path;

    if let (Some(ref field), Some(ref env_var)) =
        (&tool_config.vault_field, &tool_config.env_var)
    {
        let value = fetch_secret(vault_path, field, vault_addr)?;
        env_vars.insert(env_var.clone(), value);
    } else if let Some(ref fields) = tool_config.fields {
        for field_config in fields {
            let value = fetch_secret(
                vault_path,
                &field_config.vault_field,
                vault_addr,
            )?;
            env_vars.insert(field_config.env_var.clone(), value);
        }
    }

    Ok(env_vars)
}
