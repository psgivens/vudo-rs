# vudo-rs - Project Documentation

## Overview

This is a Rust rewrite of the Python-based `vudo` (Vault User Do) CLI tool. It wraps CLI commands and injects secrets from HashiCorp Vault as environment variables.

**Key principle:** Secrets are fetched on-demand from Vault and passed via environment variables. They never touch disk.

## Architecture

### Module Structure

This project uses a Cargo workspace with two packages:

```
vudo-rs/
├── Cargo.toml                    # Workspace root
├── vudo-cli/                     # Main CLI application
│   ├── Cargo.toml
│   └── src/
│       ├── main.rs               # Entry point
│       ├── cli.rs                # CLI parsing and error handling (clap)
│       ├── config.rs             # Configuration loading and validation
│       ├── vault.rs              # Vault CLI integration
│       ├── wrapper.rs            # Tool execution wrapper
│       ├── secure.rs             # Secure mode socket server (Phase 2)
│       └── exceptions.rs         # Error types (thiserror)
└── vudo-intercept/               # LD_PRELOAD interceptor library
    ├── Cargo.toml
    └── src/
        ├── lib.rs                # Library entry point
        ├── getenv_hook.rs        # getenv() interception (Phase 3)
        └── socket_client.rs      # Unix socket client (Phase 3)
```

### Data Flow

1. **Parse CLI** → `cli.rs` uses clap to parse arguments
2. **Load Config** → `config.rs` loads `~/.config/vudo/config.toml`
3. **Resolve Templates** → Replace `{username}` and `{env}` in vault paths
4. **Fetch Secrets** → `vault.rs` calls `vault kv get` subprocess
5. **Execute Tool** → `wrapper.rs` spawns subprocess with secrets in environment
6. **Pass Through I/O** → Inherit stdin/stdout/stderr for transparent UX

## Design Decisions

### Why Rust?

- **Single binary** - No Python runtime dependency
- **Fast startup** - Critical for CLI tools that are invoked frequently
- **Memory safety** - No runtime errors from null pointers or buffer overflows
- **Cross-platform** - Easy distribution via single binary

### Dependencies

- `clap` - Command-line argument parsing with derive macros
- `serde` + `toml` - Configuration file deserialization
- `thiserror` - Error type definitions
- `dirs` - Cross-platform config directory paths
- `which` - Checking if tools exist in PATH

### Error Handling

Uses thiserror for structured error types:
- `ConfigError` - Configuration file issues
- `VaultError` - Vault CLI communication errors
- `SecretNotFoundError` - Secret doesn't exist at path
- `ToolNotFoundError` - Wrapped tool not found in PATH

All errors provide actionable user-facing messages with troubleshooting hints.

### Configuration

TOML format at `~/.config/vudo/config.toml`:

```toml
[global]
vault_user = "username"      # Optional
vault_addr = "https://..."   # Optional
default_env = "prod"         # Optional

[tools.toolname]
vault_path = "kv/private/{username}/{tool}/{env}"
vault_field = "token"
env_var = "TOOL_TOKEN"

# OR multiple fields:
fields = [
    {vault_field = "key1", env_var = "VAR1"},
    {vault_field = "key2", env_var = "VAR2"}
]
```

Template variables `{username}` and `{env}` are resolved at runtime.

### Default Tool Discovery

If a tool isn't explicitly configured, vudo uses sensible defaults:
- Vault path: `kv/private/{username}/{tool}/{env}`
- Field: `token`
- Env var: `{TOOL}_TOKEN` (uppercased)

This allows `vudo <any-tool>` to work without explicit config.

## Implementation Notes

### Vault Integration

We shell out to the `vault` CLI rather than using an HTTP client:
- ✅ Reuses existing vault authentication
- ✅ Respects `VAULT_ADDR` and `VAULT_TOKEN` environment
- ✅ No need to reimplement Vault auth flows
- ✅ Maintains audit trail (Vault sees requests from user's token)

### Subprocess Execution

For executing wrapped tools, we use `Command::spawn()` with inherited stdio:
```rust
Command::new(tool)
    .args(args)
    .envs(&env_vars)
    .stdin(Stdio::inherit())
    .stdout(Stdio::inherit())
    .stderr(Stdio::inherit())
    .status()
```

This provides transparent passthrough:
- Interactive prompts work
- Colors are preserved
- Exit codes are preserved
- Ctrl+C propagates correctly

### Shell Mode

For `vudo shell glab jira`:
1. Fetch secrets for all specified tools
2. Merge environment variables
3. `exec()` the user's shell with secrets in environment
4. Shell inherits secrets, vudo process terminates

Uses `os::unix::process::CommandExt::exec()` to replace the current process.

## Testing Strategy

### Unit Tests
- Configuration parsing and validation
- Template resolution
- Error message formatting

### Integration Tests
- End-to-end with mock vault (if feasible)
- Test default tool discovery
- Test multi-field secrets (AWS pattern)

### Manual Testing
- `--dry-run` mode for safe testing
- `--verbose` for debugging
- Test with real vault instance

## Feature Parity with Python Version

| Feature | Python | Rust | Notes |
|---------|--------|------|-------|
| Basic tool wrapping | ✅ | ✅ | |
| TOML config | ✅ | ✅ | |
| Template variables | ✅ | ✅ | {username}, {env} |
| Default tool discovery | ✅ | ✅ | |
| Multi-field secrets | ✅ | ✅ | AWS pattern |
| Shell mode | ✅ | ✅ | |
| Dry-run mode | ✅ | ✅ | |
| Verbose logging | ✅ | ✅ | |
| Error messages | ✅ | ✅ | |
| --env flag | ✅ | ✅ | |

## Future Enhancements

### Potential Features
- [ ] Shell completion scripts (bash, zsh, fish)
- [ ] Man page generation
- [ ] Config file validation command (`vudo config validate`)
- [ ] List configured tools (`vudo list`)
- [ ] Test vault connection (`vudo test <tool>`)
- [ ] Support for additional secret backends (AWS Secrets Manager, etc.)
- [ ] Caching layer (optional, configurable TTL)

### Out of Scope
- Vault installation or setup
- Vault authentication handling
- Secret rotation
- GUI or web interface
- Tool installation

## Development Workflow

### Building
```bash
# Debug build
cargo build

# Release build (optimized)
cargo build --release

# Install locally
cargo install --path .
```

### Testing
```bash
# Run tests
cargo test

# With output
cargo test -- --nocapture

# Specific test
cargo test test_name
```

### Linting and Formatting
```bash
# Clippy
cargo clippy -- -D warnings

# Format
cargo fmt

# Check formatting
cargo fmt -- --check
```

### Release Process
1. Update version in `Cargo.toml`
2. Update `CHANGELOG.md`
3. Build release binary: `cargo build --release`
4. Test release binary
5. Tag release: `git tag v0.x.0`
6. Push tag: `git push --tags`

## Security Considerations

### Secrets Handling
- ✅ Secrets never written to disk
- ✅ Secrets only in process memory
- ✅ Environment variables cleared when process exits
- ✅ No caching (fetch from Vault every time)

### Vault Authentication
- Relies on user's existing vault authentication
- Does not handle vault login or token management
- Vault token is in user's `~/.vault-token` (Vault's responsibility)

### Environment Variables
Secrets are passed via environment variables:
- ✅ Industry standard (AWS CLI, Docker, etc.)
- ✅ Process-scoped (not visible to other users)
- ⚠️ Child processes inherit environment (expected behavior)
- ⚠️ Visible in `/proc/<pid>/environ` (OS limitation)

Trade-off: Environment variables are the most compatible way to pass secrets to CLI tools.

## Troubleshooting

### Common Issues

**"Vault CLI Not Found"**
- Vault not installed or not in PATH
- Solution: Install Vault from https://www.vaultproject.io/downloads

**"Authentication may have expired"**
- Vault token expired
- Solution: Run `vault login`

**"Secret Not Found"**
- Secret doesn't exist at specified path
- Check path in config file
- Verify with `vault kv get <path>`

**"Tool Not Found"**
- Wrapped tool (glab, jira, etc.) not installed
- Solution: Install the tool first

### Debugging

Use `--verbose` flag to see:
- Vault path being queried
- Field mappings
- Command being executed

Use `--dry-run` to preview without executing:
```bash
vudo --dry-run --verbose glab repo list
```

## Coding Standards

### Rust Style
- Follow official Rust style guide (rustfmt)
- Use `cargo clippy` and address all warnings
- Descriptive variable names (per user preference)
- Always include type hints where not inferred

### Error Handling
- Use `Result<T>` return types
- Provide context in error messages
- Include actionable troubleshooting hints
- Never panic in user-facing code

### Documentation
- Document public APIs with `///` doc comments
- Explain WHY not WHAT in comments
- Keep comments minimal (code should be self-documenting)

## Comparison: Rust vs Python Implementation

| Aspect | Python | Rust |
|--------|--------|------|
| Binary size | ~20MB (with interpreter) | ~3-5MB (static) |
| Startup time | ~50-100ms | ~1-5ms |
| Memory | ~10-20MB | ~2-5MB |
| Dependencies | Python 3.9+, packages | None (static binary) |
| Distribution | pip/pipx | Copy binary |
| Type safety | Runtime (limited) | Compile-time |
| Performance | Fast enough | Faster |

The Rust version is ideal for:
- Users without Python
- Performance-critical environments
- Embedded/minimal systems
- Cross-platform distribution

## References

- Original Python implementation: [vudo](https://git.tmaws.io/Phillip.Givens/vudo)
- HashiCorp Vault: https://www.vaultproject.io/
- Clap: https://docs.rs/clap/
- Thiserror: https://docs.rs/thiserror/

## Secure Mode

vudo-rs uses **LD_PRELOAD interception by default** to prevent secrets from appearing in `/proc/<pid>/environ`.

### How It Works

**Secure Mode (default):**
- Parent vudo process creates Unix socket
- Spawns child with `LD_PRELOAD=libvudo_env.so`
- Interceptor hooks `getenv()` calls
- Secrets served via socket on-demand
- Never appear in child's environment

**Traditional Mode (opt-in with `--use-env-vars`):**
- Secrets passed via environment variables
- Visible in `/proc/<pid>/environ` and `ps eww`

### Language Limitations

**IMPORTANT:** Secure mode (LD_PRELOAD) only works with tools that call the C `getenv()` function.

Many modern tools don't use `getenv()`:
- **Go programs**: Read `/proc/self/environ` directly
- **Python programs**: Cache `os.environ` at startup
- **Node.js/Ruby**: Cache environment at startup

**Auto-Detection:** vudo automatically detects incompatible tools and falls back to traditional mode:

```bash
$ vudo glab repo list
⚠️  Go binary detected: glab
   Secure mode doesn't work with Go (doesn't use C getenv)
   Falling back to traditional mode
```

Detection checks:
- Go: No `getenv` in dynamic symbols + contains `runtime.` or `golang.org` strings
- Python: Tool name is `python`/`python3`, shebang contains `python`, or path contains `python/`
- Node.js/Ruby: Shebang contains `node` or `ruby`

### Compatible Tools

**Works with (C/C++ binaries that use libc getenv):**
- C/C++ compiled tools that dynamically link libc ✅
- Rust binaries (if they use libc) ✅

**Auto-detects and falls back (incompatible):**
- **Go binaries** (glab, gh, kubectl, terraform) - Don't use C getenv() ⚠️
- **Python** (jira, awscli) - Caches environment at startup ⚠️
- **Node.js/Ruby scripts** - Cache environment at startup ⚠️

When an incompatible tool is detected, vudo automatically falls back to traditional environment variable mode.

### Usage

```bash
# Default: Secure mode (LD_PRELOAD)
vudo glab repo list

# Use traditional environment variables
vudo --use-env-vars glab repo list

# Disable secure mode globally in config
[global]
secure_mode = false
```

See [SECURE-MODE.md](SECURE-MODE.md) for complete documentation.

