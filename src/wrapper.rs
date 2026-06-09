use std::collections::HashMap;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};

use crate::config::{get_tool_config, get_username, resolve_templates, Config};
use crate::exceptions::{Result, VudoError};
use crate::vault::fetch_tool_secrets;

pub fn execute_tool(
    tool: &str,
    args: &[String],
    config: &Config,
    env_name: &str,
    dry_run: bool,
    verbose: bool,
) -> Result<i32> {
    if which::which(tool).is_err() {
        return Err(VudoError::ToolNotFoundError {
            tool: tool.to_string(),
        });
    }

    let tool_config = get_tool_config(tool, config);

    let username = get_username(&config.global);
    let resolved_config = resolve_templates(config, &username, env_name)?;
    let tool_config = resolved_config
        .tools
        .get(tool)
        .unwrap_or(&tool_config)
        .clone();

    if dry_run {
        display_dry_run(tool, args, &tool_config);
        return Ok(0);
    }

    let vault_addr = config.global.vault_addr.as_deref();

    if verbose {
        println!("[DEBUG] Fetching secrets from Vault...");
        if let Some(addr) = vault_addr {
            println!("[DEBUG] Vault address: {}", addr);
        }
        println!("[DEBUG] Vault path: {}", tool_config.vault_path);
        if let (Some(ref field), Some(ref env_var)) =
            (&tool_config.vault_field, &tool_config.env_var)
        {
            println!("[DEBUG] Field: {} → {}", field, env_var);
        } else if let Some(ref fields) = tool_config.fields {
            for field_config in fields {
                println!(
                    "[DEBUG] Field: {} → {}",
                    field_config.vault_field, field_config.env_var
                );
            }
        }
    }

    let env_vars = fetch_tool_secrets(&tool_config, vault_addr)?;

    if verbose {
        println!("[DEBUG] Executing: {} {}", tool, args.join(" "));
    }

    let status = Command::new(tool)
        .args(args)
        .envs(&env_vars)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                VudoError::ToolNotFoundError {
                    tool: tool.to_string(),
                }
            } else {
                VudoError::VaultError(format!("Failed to execute '{}': {}", tool, e))
            }
        })?;

    Ok(status.code().unwrap_or(1))
}

fn display_dry_run(tool: &str, args: &[String], tool_config: &crate::config::ToolConfig) {
    println!("Dry Run Mode");
    println!("{}", "━".repeat(40));
    println!("\nWould fetch secrets:");

    let vault_path = &tool_config.vault_path;

    if let (Some(ref field), Some(ref env_var)) =
        (&tool_config.vault_field, &tool_config.env_var)
    {
        println!("  • {} (field: {})", vault_path, field);
        println!("    → {}", env_var);
    } else if let Some(ref fields) = tool_config.fields {
        for field_config in fields {
            println!(
                "  • {} (field: {})",
                vault_path, field_config.vault_field
            );
            println!("    → {}", field_config.env_var);
        }
    }

    println!("\nWould execute:");
    println!("  {} {}", tool, args.join(" "));
    println!("\n(Not executing - dry run mode)");
}

pub fn launch_shell(
    tools: &[String],
    config: &Config,
    env_name: &str,
    verbose: bool,
) -> Result<()> {
    if tools.is_empty() {
        return Err(VudoError::ConfigError(
            "At least one tool must be specified for shell command".to_string(),
        ));
    }

    let mut env_vars = HashMap::new();
    let vault_addr = config.global.vault_addr.as_deref();
    let username = get_username(&config.global);

    for tool in tools {
        let tool_config = get_tool_config(tool, config);

        let resolved_config = resolve_templates(config, &username, env_name)?;
        let tool_config = resolved_config
            .tools
            .get(tool)
            .unwrap_or(&tool_config)
            .clone();

        if verbose {
            println!("[DEBUG] Fetching secrets for {}...", tool);
            if let Some(addr) = vault_addr {
                println!("[DEBUG] Vault address: {}", addr);
            }
            println!("[DEBUG] Vault path: {}", tool_config.vault_path);
            if let (Some(ref field), Some(ref env_var)) =
                (&tool_config.vault_field, &tool_config.env_var)
            {
                println!("[DEBUG] Field: {} → {}", field, env_var);
            } else if let Some(ref fields) = tool_config.fields {
                for field_config in fields {
                    println!(
                        "[DEBUG] Field: {} → {}",
                        field_config.vault_field, field_config.env_var
                    );
                }
            }
        }

        let secrets = fetch_tool_secrets(&tool_config, vault_addr)?;
        env_vars.extend(secrets);
    }

    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".to_string());

    if verbose {
        println!("[DEBUG] Launching shell: {}", shell);
        println!(
            "[DEBUG] Environment variables set: {}",
            env_vars.keys().cloned().collect::<Vec<_>>().join(", ")
        );
    }

    let error = Command::new(&shell).envs(&env_vars).exec();

    Err(VudoError::VaultError(format!(
        "Failed to launch shell: {}",
        error
    )))
}
