# Contributing to vudo-rs

Thank you for considering contributing to vudo-rs!

## Development Setup

### Prerequisites

- Rust 1.70+ (install via [rustup](https://rustup.rs/))
- HashiCorp Vault CLI (for testing)
- Git

### Getting Started

```bash
# Clone the repository
git clone <repository-url>
cd vudo-rs

# Build the project
cargo build

# Run tests
cargo test

# Run the binary
cargo run -- --help

# Or use the built binary directly
./target/debug/vudo --help
```

## Project Structure

```
vudo-rs/
├── src/
│   ├── main.rs          # Entry point
│   ├── cli.rs           # CLI parsing and error handling
│   ├── config.rs        # Configuration loading and validation
│   ├── vault.rs         # Vault CLI integration
│   ├── wrapper.rs       # Tool execution wrapper
│   └── exceptions.rs    # Error types
├── Cargo.toml           # Dependencies and metadata
├── README.md            # User documentation
├── CLAUDE.md            # Developer documentation
└── example-config.toml  # Example configuration
```

## Development Workflow

### 1. Make Changes

Create a feature branch:
```bash
git checkout -b feature/my-feature
```

Make your changes to the source code.

### 2. Format and Lint

Before committing, ensure code is formatted and passes linting:

```bash
# Format code
cargo fmt

# Check formatting (CI check)
cargo fmt -- --check

# Run clippy linter
cargo clippy -- -D warnings
```

### 3. Test

Run the test suite:

```bash
# Run all tests
cargo test

# Run specific test
cargo test test_name

# Run tests with output
cargo test -- --nocapture
```

### 4. Build

Build both debug and release versions:

```bash
# Debug build (faster compilation)
cargo build

# Release build (optimized)
cargo build --release
```

### 5. Manual Testing

Test with dry-run mode to avoid needing real Vault secrets:

```bash
# Test basic functionality
./target/debug/vudo --dry-run echo hello

# Test environment flag
./target/debug/vudo --dry-run --env staging ls

# Test verbose output
./target/debug/vudo --dry-run --verbose cat test.txt
```

### 6. Commit

Follow conventional commit format:

```bash
git add .
git commit -m "feat: add new feature"
```

Commit types:
- `feat:` - New feature
- `fix:` - Bug fix
- `docs:` - Documentation only
- `style:` - Code style changes (formatting, etc.)
- `refactor:` - Code refactoring
- `test:` - Adding or updating tests
- `chore:` - Maintenance tasks

## Code Style

### Rust Conventions

- Follow official [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/)
- Use `rustfmt` for consistent formatting
- Address all `clippy` warnings
- Use descriptive variable names (as per project preference)
- Add type annotations where clarity helps

### Error Handling

- Use `Result<T>` return types for fallible operations
- Provide user-friendly error messages with context
- Include actionable troubleshooting hints in error messages
- Never use `panic!()` in user-facing code paths

### Documentation

- Document public APIs with `///` doc comments
- Explain **why** not **what** in comments
- Keep comments minimal - code should be self-documenting
- Update README.md for user-visible changes
- Update CLAUDE.md for architecture/implementation changes

## Testing

### Unit Tests

Add unit tests in the same file as the code:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_my_function() {
        assert_eq!(my_function(), expected);
    }
}
```

### Integration Tests

For end-to-end testing, consider:
- Mock vault responses
- Test with example config files
- Test error conditions

## Adding New Features

### Example: Adding a New CLI Flag

1. Update `cli.rs` - add the flag to the `Cli` struct:
```rust
#[derive(Parser, Debug)]
pub struct Cli {
    // ... existing fields ...
    
    #[arg(long = "my-flag", help = "My new flag")]
    pub my_flag: bool,
}
```

2. Use the flag in `wrapper.rs` or appropriate module:
```rust
pub fn execute_tool(
    tool: &str,
    args: &[String],
    config: &Config,
    my_flag: bool,  // Add parameter
    // ... other params ...
) -> Result<i32> {
    if my_flag {
        // Handle the flag
    }
    // ... rest of implementation ...
}
```

3. Add tests for the new flag
4. Update documentation in README.md
5. Add entry to CHANGELOG.md

### Example: Adding Config Option

1. Update `config.rs` - add field to appropriate struct:
```rust
#[derive(Debug, Deserialize, Clone)]
pub struct GlobalConfig {
    // ... existing fields ...
    pub my_option: Option<String>,
}
```

2. Update validation if needed
3. Use the option in relevant modules
4. Update `example-config.toml` with example usage
5. Document in README.md

## Release Process

1. Update version in `Cargo.toml`
2. Update `CHANGELOG.md` with changes
3. Commit changes: `git commit -m "chore: bump version to X.Y.Z"`
4. Create tag: `git tag -a vX.Y.Z -m "Release X.Y.Z"`
5. Build release binary: `cargo build --release`
6. Test release binary thoroughly
7. Push: `git push && git push --tags`

## Troubleshooting Development Issues

### Cargo build fails

```bash
# Clean and rebuild
cargo clean
cargo build
```

### Clippy warnings

```bash
# See all warnings
cargo clippy

# Auto-fix some issues
cargo clippy --fix
```

### Tests fail

```bash
# Run with output to see details
cargo test -- --nocapture

# Run specific test with output
cargo test test_name -- --nocapture
```

## Getting Help

- Check existing [Issues](link-to-issues)
- Review the [CLAUDE.md](./CLAUDE.md) developer documentation
- Ask questions in discussions or issues

## License

By contributing, you agree that your contributions will be licensed under the MIT License.
