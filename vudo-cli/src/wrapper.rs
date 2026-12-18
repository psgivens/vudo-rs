use std::collections::HashMap;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};

use crate::config::{get_tool_config, get_username, resolve_templates, Config};
use crate::exceptions::{Result, VudoError};
use crate::secure::SecretServer;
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

/// Execute a tool in secure mode using LD_PRELOAD interception
///
/// This function creates a Unix socket server to serve secrets, then spawns the child
/// process with LD_PRELOAD set to load the interceptor library. Secrets are never
/// placed in the child's environment variables.
///
/// **Python Limitation:** Python-based tools cache environment variables at interpreter
/// startup and don't call getenv(), so LD_PRELOAD interception doesn't work. This function
/// automatically detects Python tools and falls back to traditional mode.
pub fn execute_tool_secure(
    tool: &str,
    args: &[String],
    config: &Config,
    env_name: &str,
    dry_run: bool,
    verbose: bool,
    skip_compatibility_check: bool,
) -> Result<i32> {
    if which::which(tool).is_err() {
        return Err(VudoError::ToolNotFoundError {
            tool: tool.to_string(),
        });
    }

    // Check if this tool is incompatible with secure mode (unless --let-it-fail is set)
    if !skip_compatibility_check {
        if let Some(reason) = should_skip_secure_mode(tool) {
            eprintln!("❌ Secure mode is not compatible with this tool\n");
            eprintln!("{}\n", reason);
            eprintln!("💡 To use this tool, run with --use-env-vars flag:");
            eprintln!("   vudo-rs --use-env-vars {} {}\n", tool, args.join(" "));
            eprintln!("💡 Or use --let-it-fail to force LD_PRELOAD mode (will likely fail):");
            eprintln!("   vudo-rs --let-it-fail {} {}\n", tool, args.join(" "));
            return Err(VudoError::ConfigError(
                "Tool incompatible with secure mode. Use --use-env-vars flag.".to_string()
            ));
        }
    } else if verbose {
        eprintln!("⚠️  --let-it-fail: Skipping compatibility checks");
        eprintln!("   LD_PRELOAD mode may not work with this tool\n");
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
        display_dry_run_secure(tool, args, &tool_config);
        return Ok(0);
    }

    let vault_addr = config.global.vault_addr.as_deref();

    if verbose {
        println!("[DEBUG] Secure mode enabled");
        println!("[DEBUG] Fetching secrets from Vault...");
        if let Some(addr) = vault_addr {
            println!("[DEBUG] Vault address: {}", addr);
        }
        println!("[DEBUG] Vault path: {}", tool_config.vault_path);
    }

    // Fetch secrets from Vault
    let secrets = fetch_tool_secrets(&tool_config, vault_addr)?;

    if verbose {
        println!(
            "[DEBUG] Fetched {} secret(s)",
            secrets.keys().len()
        );
    }

    // Create secret server
    let pid = std::process::id();
    let mut server = SecretServer::new(pid, secrets.clone()).map_err(|e| {
        VudoError::VaultError(format!("Failed to create secret server: {}", e))
    })?;

    let socket_path = server.socket_path().to_string();

    if verbose {
        println!("[DEBUG] Secret server listening on {}", socket_path);
    }

    // Start serving secrets in background thread
    server.serve().map_err(|e| {
        VudoError::VaultError(format!("Failed to start secret server: {}", e))
    })?;

    // Find interceptor library
    let lib_path = find_libvudo_env()?;

    if verbose {
        println!("[DEBUG] Using interceptor library: {}", lib_path);
    }

    // Prepare environment for child process
    let mut env_vars: HashMap<String, String> = std::env::vars().collect();

    // Set LD_PRELOAD
    env_vars.insert("LD_PRELOAD".to_string(), lib_path);

    // Tell interceptor where to connect
    env_vars.insert("VUDO_SOCKET".to_string(), socket_path);

    // Tell interceptor which variables to intercept
    let intercept_vars = secrets
        .keys()
        .map(|k| k.as_str())
        .collect::<Vec<_>>()
        .join(",");
    env_vars.insert("VUDO_INTERCEPT_VARS".to_string(), intercept_vars.clone());

    // Remove actual secrets from environment (they'll be served via socket)
    for key in secrets.keys() {
        env_vars.remove(key);
    }

    if verbose {
        println!(
            "[DEBUG] Intercepting variables: {}",
            intercept_vars
        );
        println!("[DEBUG] Executing: {} {}", tool, args.join(" "));
    }

    // Spawn child process
    let status = Command::new(tool)
        .args(args)
        .env_clear()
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

    // Server drops here, cleaning up socket automatically
    if verbose {
        println!("[DEBUG] Child process exited, cleaning up socket");
    }

    Ok(status.code().unwrap_or(1))
}

/// Find the libvudo_env.so interceptor library
fn find_libvudo_env() -> Result<String> {
    let candidates = [
        "/usr/local/lib/libvudo_env.so",
        "/usr/lib/libvudo_env.so",
        "/usr/lib64/libvudo_env.so",
        "./target/release/libvudo_env.so",
        "./target/debug/libvudo_env.so",
        "../target/release/libvudo_env.so",
        "../target/debug/libvudo_env.so",
    ];

    for path in &candidates {
        if std::path::Path::new(path).exists() {
            return Ok(path.to_string());
        }
    }

    Err(VudoError::ConfigError(
        "libvudo_env.so not found. Please install it:\n\
         \n\
         cargo build --release\n\
         sudo cp target/release/libvudo_env.so /usr/local/lib/\n\
         sudo chmod 644 /usr/local/lib/libvudo_env.so\n\
         sudo ldconfig"
            .to_string(),
    ))
}

/// Detect if a tool is incompatible with secure mode (LD_PRELOAD)
///
/// Returns Some(reason) if the tool won't work with LD_PRELOAD interception:
/// - Python: reads environment at startup, not via getenv()
/// - Go: doesn't use C getenv(), reads /proc/self/environ directly
/// - Other interpreted languages with similar behavior
///
/// Returns None if the tool should work with secure mode.
fn should_skip_secure_mode(tool: &str) -> Option<String> {
    // Check if the tool itself is python/python3
    if tool == "python" || tool == "python3" || tool.ends_with("/python") || tool.ends_with("/python3") {
        return Some(format!("⚠️  Python tool detected: {}\n   Secure mode doesn't work with Python (environment cached at startup)", tool));
    }

    // Try to resolve the tool path and check its properties
    match which::which(tool) {
        Ok(tool_path) => {
            // Check if it's a Go binary by checking if getenv is in its dynamic symbols
            // Go programs don't call C's getenv(), so they won't have it in their symbol table
            if let Ok(output) = std::process::Command::new("nm")
                .arg("-D")
                .arg(&tool_path)
                .output()
            {
                let nm_output = String::from_utf8_lossy(&output.stdout);
                // If binary is dynamically linked but doesn't have getenv symbol, likely Go
                if !nm_output.is_empty() && !nm_output.contains(" getenv") {
                    // Confirm it's Go by looking for Go-specific strings
                    if let Ok(output) = std::process::Command::new("strings")
                        .arg(&tool_path)
                        .output()
                    {
                        let strings_output = String::from_utf8_lossy(&output.stdout);
                        if strings_output.contains("runtime.") || strings_output.contains("golang.org") || strings_output.contains("Go build") {
                            return Some(format!("⚠️  Go binary detected: {}\n   Secure mode doesn't work with Go (doesn't use C getenv)", tool));
                        }
                    }
                }
            }

            // Read the first line to check for shebang
            if let Ok(mut file) = std::fs::File::open(&tool_path) {
                use std::io::Read;
                let mut buffer = [0u8; 256];
                if let Ok(n) = file.read(&mut buffer) {
                    if n > 2 && buffer[0] == b'#' && buffer[1] == b'!' {
                        // Found shebang, check if it contains "python"
                        let shebang = String::from_utf8_lossy(&buffer[..n.min(100)]);
                        if shebang.contains("python") {
                            return Some(format!("⚠️  Python script detected: {}\n   Secure mode doesn't work with Python (environment cached at startup)", tool));
                        }
                        // Check for other interpreted languages
                        if shebang.contains("node") || shebang.contains("ruby") {
                            return Some(format!("⚠️  Interpreted script detected: {}\n   Secure mode doesn't work with {} (environment cached at startup)", tool, if shebang.contains("node") { "Node.js" } else { "Ruby" }));
                        }
                    }
                }
            }

            // Check if the resolved path contains "python" in its directory structure
            // (e.g., /home/user/.local/share/pipx/venvs/jira/bin/python)
            if let Some(path_str) = tool_path.to_str() {
                if path_str.contains("/python") || path_str.contains("python/") {
                    return Some(format!("⚠️  Python tool detected: {}\n   Secure mode doesn't work with Python (environment cached at startup)", tool));
                }
            }
        }
        Err(_) => {}
    }

    None
}

fn display_dry_run_secure(tool: &str, args: &[String], tool_config: &crate::config::ToolConfig) {
    println!("Dry Run Mode (Secure)");
    println!("{}", "━".repeat(40));
    println!("\nMode: Secure (LD_PRELOAD interception)");
    println!("Socket: /tmp/vudo-{}.sock", std::process::id());

    println!("\nWould fetch secrets:");

    let vault_path = &tool_config.vault_path;

    if let (Some(ref field), Some(ref env_var)) =
        (&tool_config.vault_field, &tool_config.env_var)
    {
        println!("  • {} (field: {})", vault_path, field);
        println!("    → {} (via socket)", env_var);
    } else if let Some(ref fields) = tool_config.fields {
        for field_config in fields {
            println!(
                "  • {} (field: {})",
                vault_path, field_config.vault_field
            );
            println!("    → {} (via socket)", field_config.env_var);
        }
    }

    println!("\nWould set environment:");
    println!("  • LD_PRELOAD=/path/to/libvudo_env.so");
    println!("  • VUDO_SOCKET=/tmp/vudo-{}.sock", std::process::id());
    println!("  • VUDO_INTERCEPT_VARS=<variable-list>");

    println!("\nWould execute:");
    println!("  {} {}", tool, args.join(" "));
    println!("\n(Not executing - dry run mode)");
}
