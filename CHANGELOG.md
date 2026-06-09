# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.0] - 2026-06-09

### Added
- Initial Rust implementation of vudo
- Complete feature parity with Python version
- CLI argument parsing with clap
- TOML configuration file support
- Vault integration for secret fetching
- Support for single and multiple secrets per tool
- Template variable substitution ({username}, {env})
- Default tool discovery pattern
- Interactive shell mode
- Dry-run mode for testing
- Verbose logging
- Comprehensive error handling with user-friendly messages
- Cross-platform support (Linux, macOS, Windows)

### Features
- Single static binary (no runtime dependencies)
- Fast startup and execution
- Memory efficient
- Type-safe configuration handling
- Transparent I/O passthrough for wrapped commands
- Environment-specific secret fetching (prod/staging/dev)

### Documentation
- README with installation and usage instructions
- Example configuration file
- License (MIT)
- This changelog
