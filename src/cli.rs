use clap::{ArgAction, Parser};

use crate::config::load_config;
use crate::exceptions::VudoError;
use crate::wrapper::{execute_tool, launch_shell};

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Parser, Debug)]
#[command(
    name = "vudo",
    version = VERSION,
    about = "Vudo - Vault User Do\n\nSecurely execute CLI tools with secrets from HashiCorp Vault.",
    long_about = "Vudo - Vault User Do\n\nSecurely execute CLI tools with secrets from HashiCorp Vault.\n\nExamples:\n  vudo glab repo list\n  vudo --env staging glab repo list\n  vudo --dry-run glab issue create"
)]
pub struct Cli {
    #[arg(short = 'e', long = "env", default_value = "prod", help = "Environment (prod/staging/dev)")]
    pub env: String,

    #[arg(long = "dry-run", action = ArgAction::SetTrue, help = "Show what would happen without executing")]
    pub dry_run: bool,

    #[arg(short = 'v', long = "verbose", action = ArgAction::SetTrue, help = "Show verbose output")]
    pub verbose: bool,

    #[arg(required = true, help = "Tool to execute")]
    pub tool: String,

    #[arg(trailing_var_arg = true, allow_hyphen_values = true, help = "Arguments to pass to the tool")]
    pub args: Vec<String>,
}

pub fn run() -> anyhow::Result<()> {
    let cli = Cli::parse();

    let config = match load_config() {
        Ok(cfg) => cfg,
        Err(e) => {
            handle_error(&e, cli.verbose);
            std::process::exit(2);
        }
    };

    if cli.tool == "shell" {
        if cli.args.is_empty() {
            eprintln!("❌ Error: Specify at least one tool");
            eprintln!("   Usage: vudo shell glab jira");
            std::process::exit(2);
        }
        match launch_shell(&cli.args, &config, &cli.env, cli.verbose) {
            Ok(_) => std::process::exit(0),
            Err(e) => {
                handle_error(&e, cli.verbose);
                std::process::exit(2);
            }
        }
    }

    match execute_tool(
        &cli.tool,
        &cli.args,
        &config,
        &cli.env,
        cli.dry_run,
        cli.verbose,
    ) {
        Ok(exit_code) => std::process::exit(exit_code),
        Err(e) => {
            handle_error(&e, cli.verbose);
            std::process::exit(2);
        }
    }
}

fn handle_error(error: &VudoError, verbose: bool) {
    match error {
        VudoError::ConfigError(msg) => {
            eprintln!("❌ Configuration Error");
            eprintln!("   {}", msg);
            eprintln!("\n💡 Check your config file:");
            eprintln!("   ~/.config/vudo/config.toml");
        }
        VudoError::VaultError(msg) => {
            eprintln!("❌ Vault Error");
            eprintln!("   {}", msg);

            let msg_lower = msg.to_lowercase();
            if msg_lower.contains("authentication") || msg_lower.contains("expired") {
                eprintln!("\n💡 Authentication may have expired");
                eprintln!("   Run: vault login");
            } else if msg_lower.contains("connect") || msg_lower.contains("network") {
                eprintln!("\n💡 Network connectivity issue");
                eprintln!("   Check VPN connection or DNS resolution");
            }
        }
        VudoError::SecretNotFoundError { path, field } => {
            eprintln!("❌ Secret Not Found");
            eprintln!("   Path: {}", path);
            eprintln!("   Field: {}", field);
            eprintln!("\n💡 Check configuration:");
            eprintln!("   1. Verify secret exists in Vault");
            eprintln!("   2. Check path in ~/.config/vudo/config.toml");
            eprintln!("   3. Run: vault kv get {}", path);
        }
        VudoError::ToolNotFoundError { tool } => {
            eprintln!("❌ Tool Not Found");
            eprintln!("   Command '{}' not found in PATH", tool);
            eprintln!("\n💡 Install the tool before using vudo");
        }
        VudoError::IoError(e) => {
            eprintln!("❌ IO Error");
            eprintln!("   {}", e);
        }
        VudoError::TomlError(e) => {
            eprintln!("❌ TOML Parse Error");
            eprintln!("   {}", e);
        }
    }

    if verbose {
        eprintln!("\n📋 Full error: {:?}", error);
    } else {
        eprintln!("\n💡 Run with --verbose to see more details");
    }
}
