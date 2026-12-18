# vudo-rs - Vault User Do (Rust Implementation)

A Rust rewrite of [vudo](https://git.tmaws.io/Phillip.Givens/vudo) - a command-line wrapper that fetches secrets from HashiCorp Vault and injects them as environment variables when calling CLI tools.

**vudo** is like `sudo` for Vault - it fetches secrets on-demand and passes them to your tools securely.

## Why Rust?

This is a Rust implementation of the original Python version with the following benefits:

- ✅ **Single static binary** - No Python runtime required
- ✅ **Fast startup** - Near-instant execution
- ✅ **Memory efficient** - Minimal resource footprint
- ✅ **Cross-platform** - Easy to distribute and install
- ✅ **Type safety** - Compile-time guarantees
- ✅ **Secure mode** - LD_PRELOAD secret protection (new!)

## What Problem Does This Solve?

CLI tools like `glab` (GitLab CLI) and `jira` require Personal Access Tokens (PATs) for authentication, which are typically stored in local configuration files. This creates security risks:

- ❌ Secrets stored in plaintext on disk
- ❌ Secrets can be accidentally committed or exposed
- ❌ Difficult to rotate secrets across multiple machines
- ❌ No audit trail of secret usage

**vudo solves this by:**

- ✅ Fetching secrets from Vault on-demand
- ✅ Passing secrets securely (via environment or LD_PRELOAD)
- ✅ Never storing secrets on disk
- ✅ Providing audit trail through Vault
- ✅ **Secure mode**: Secrets invisible in `/proc/<pid>/environ` (v0.2+)

## Installation

### Prerequisites

- **HashiCorp Vault CLI** installed and in PATH
  - Install: https://www.vaultproject.io/downloads
  - Must be authenticated: `vault login`
- **Target tools** (glab, jira, etc.) installed

### Install from Source

```bash
# Clone the repository
git clone <repository-url>
cd vudo-rs

# Build and install
cargo install --path .

# Verify installation
vudo --help
```

### Build Release Binary

```bash
# Build optimized binary
cargo build --release

# Binary will be at target/release/vudo
# Copy to a directory in PATH
sudo cp target/release/vudo /usr/local/bin/
```

### Install Secure Mode Library

Secure mode (LD_PRELOAD) is **enabled by default**. Install the interceptor library:

```bash
# Build and install interceptor library
cargo build --release
sudo cp target/release/libvudo_env.so /usr/local/lib/
sudo chmod 644 /usr/local/lib/libvudo_env.so
sudo ldconfig

# Verify installation
ldconfig -p | grep libvudo_env
```

See [SECURE-MODE.md](./SECURE-MODE.md) for details.

## Quick Start

### 1. Configure Tools

Create `~/.config/vudo/config.toml`:

```toml
[global]
vault_user = "your.username"  # Optional: Override $(whoami)
default_env = "prod"           # Optional: Default environment

[tools.glab]
vault_path = "kv/private/{username}/glab/{env}"
vault_field = "token"
env_var = "GITLAB_TOKEN"
description = "GitLab CLI"

[tools.jira]
vault_path = "kv/private/{username}/jira/{env}"
vault_field = "token"
env_var = "JIRA_TOKEN"
description = "Jira CLI"
```

**Template variables:**
- `{username}` - Replaced with `global.vault_user` or `$USER`
- `{env}` - Replaced with environment flag (--env) or `global.default_env`

### 2. Store Secrets in Vault

```bash
# Store GitLab token
vault kv put kv/private/$(whoami)/glab/prod token="glpat-xxxxxxxxxxxxxxxxxxxxx"

# Store Jira token
vault kv put kv/private/$(whoami)/jira/prod token="jira-token-xxxxxxxxxxxxx"
```

### 3. Use vudo to Wrap Commands

```bash
# Run glab with token from Vault (secure mode by default)
vudo glab repo list

# Run jira with token from Vault
vudo jira issue list

# Use traditional environment variables
vudo --use-env-vars glab repo list

# Use different environment
vudo --env staging glab repo list

# Dry run (see what would happen)
vudo --dry-run glab repo list
```

### 4. Interactive Shell with Multiple Secrets

```bash
# Launch shell with multiple secrets pre-loaded
vudo shell glab jira

# Now run commands without vudo prefix
glab repo list
jira issue list
exit
```

## Usage

### Basic Command Wrapping

```bash
# Fetch secret and execute command
vudo glab repo list

# With command arguments
vudo glab issue create --title "Bug report"

# Interactive commands work (editor opens)
vudo glab issue create
```

### Environment-Specific Secrets

```bash
# Use production secrets (default)
vudo glab repo list

# Use staging secrets
vudo --env staging -- glab repo list

# Use dev secrets
vudo -e dev -- glab repo list
```

### Debugging

```bash
# Show what would happen (dry run)
vudo --dry-run glab repo list

# Verbose output
vudo --verbose glab repo list
```

## Configuration

### Config File Location

`~/.config/vudo/config.toml`

### Global Settings

```toml
[global]
vault_user = "phillip.givens"              # Override username for vault paths
vault_addr = "https://vault.example.com"   # Vault server address (optional)
default_env = "prod"                       # Default environment (prod/staging/dev)
secure_mode = true                         # Secure mode enabled by default (set false to disable)
```

### Tool Configuration

**Single secret per tool:**

```toml
[tools.glab]
vault_path = "kv/private/{username}/glab/{env}"
vault_field = "token"
env_var = "GITLAB_TOKEN"
description = "GitLab CLI"
```

**Multiple secrets per tool:**

```toml
[tools.aws]
vault_path = "kv/private/{username}/aws/{env}"
description = "AWS CLI"
fields = [
    {vault_field = "access_key_id", env_var = "AWS_ACCESS_KEY_ID"},
    {vault_field = "secret_access_key", env_var = "AWS_SECRET_ACCESS_KEY"}
]
```

### Default Tool Discovery

If a tool is not explicitly configured, vudo will attempt to use default patterns:

- Vault path: `kv/private/{username}/{tool}/{env}`
- Vault field: `token`
- Environment variable: `{TOOL}_TOKEN` (uppercased)

Example: `vudo gh repo list` will try to fetch from `kv/private/$USER/gh/prod` and set `GH_TOKEN`.

## Commands

### `vudo <tool> [args...]`

Execute a tool with secrets from Vault.

```bash
vudo glab repo list
vudo jira issue list
```

### `vudo shell <tool> [<tool>...]`

Launch an interactive shell with secrets pre-loaded.

```bash
vudo shell glab jira
# Now glab and jira commands work without vudo prefix
```

## Options

- `--env <env>`, `-e <env>` - Specify environment (prod/staging/dev)
- `--use-env-vars` - Use traditional environment variable passing (instead of LD_PRELOAD)
- `--dry-run` - Show what would happen without executing
- `--verbose`, `-v` - Show detailed output
- `--help` - Show help message
- `--version` - Show version information

## How It Works

```
User: vudo glab repo list
  ↓
1. Parse command structure (tool=glab, args=[repo, list])
  ↓
2. Load config from ~/.config/vudo/config.toml
  ↓
3. Resolve templates: {username}, {env}
  ↓
4. Fetch secret from Vault: vault kv get kv/private/username/glab/prod
  ↓
5. Extract field: token
  ↓
6. Set environment variable: GITLAB_TOKEN=<secret>
  ↓
7. Execute subprocess: glab repo list
  ↓
8. Pass through stdin/stdout/stderr (transparent I/O)
  ↓
9. Exit with tool's exit code
```

**Security:** Secrets are fetched on-demand and passed via Unix socket (secure mode, default) or environment variables (traditional mode). They never touch disk.

### Secure Mode (v0.2+)

**Default behavior:** Secure mode prevents secrets from appearing in `/proc/<pid>/environ`:

```bash
# Secure mode (default) - secrets invisible in process environment
vudo glab repo list

# Traditional mode - secrets in environment variables
vudo --use-env-vars glab repo list
```

In secure mode, secrets are served via Unix domain socket using LD_PRELOAD interception. See [SECURE-MODE.md](./SECURE-MODE.md) for details.

## Differences from Python Version

This Rust implementation maintains feature parity with the Python version while providing:

- Faster startup and execution
- Single binary distribution
- Lower memory footprint
- Type-safe configuration handling

All command-line options, configuration format, and behavior are identical to the Python version.

## Development

### Project Structure

```
vudo-rs/
├── Cargo.toml                    # Workspace root
├── vudo-cli/                     # Main CLI application
│   ├── Cargo.toml
│   └── src/
│       ├── main.rs               # Entry point
│       ├── cli.rs                # CLI parsing and error handling
│       ├── config.rs             # Configuration loading and validation
│       ├── vault.rs              # Vault integration
│       ├── wrapper.rs            # Tool wrapper execution
│       ├── secure.rs             # Secure mode socket server
│       └── exceptions.rs         # Error types
├── vudo-intercept/               # LD_PRELOAD interceptor library
│   ├── Cargo.toml
│   └── src/
│       ├── lib.rs                # Library entry point
│       ├── getenv_hook.rs        # getenv() interception
│       └── socket_client.rs      # Unix socket client
└── README.md
```

### Building

```bash
# Debug build
cargo build

# Release build (optimized)
cargo build --release

# Run tests
cargo test

# Run clippy (linter)
cargo clippy

# Format code
cargo fmt
```

## Troubleshooting

### "Vault CLI Not Found"

**Problem:** `vault` command not in PATH

**Solution:**
```bash
# Install Vault CLI
# Visit https://www.vaultproject.io/downloads

# Verify installation
vault version
```

### "Authentication may have expired"

**Problem:** Vault token expired

**Solution:**
```bash
vault login
```

### "Secret Not Found"

**Problem:** Secret doesn't exist in Vault

**Solution:**
```bash
# Check vault path in config
cat ~/.config/vudo/config.toml

# Verify secret exists
vault kv get kv/private/$USER/glab/prod

# Create secret if missing
vault kv put kv/private/$USER/glab/prod token="your-token"
```

### "Tool Not Found"

**Problem:** Wrapped tool (glab, jira, etc.) not installed

**Solution:**
```bash
# Install the tool first
# Example for glab:
brew install glab  # macOS
# or download from https://gitlab.com/gitlab-org/cli
```

## License

MIT

## Authors

- Phillip Givens

## Acknowledgments

- Original Python implementation: [vudo](https://git.tmaws.io/Phillip.Givens/vudo)
- Uses HashiCorp Vault for secret management
- Built with Clap for CLI framework
