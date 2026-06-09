.PHONY: build release test clean install help

help:
	@echo "vudo-rs - Makefile"
	@echo ""
	@echo "Available targets:"
	@echo "  build     - Build debug binary"
	@echo "  release   - Build optimized release binary"
	@echo "  test      - Run tests"
	@echo "  clippy    - Run clippy linter"
	@echo "  fmt       - Format code"
	@echo "  clean     - Remove build artifacts"
	@echo "  install   - Install to ~/.cargo/bin"
	@echo "  help      - Show this help message"

build:
	cargo build

release:
	cargo build --release

test:
	cargo test

clippy:
	cargo clippy -- -D warnings

fmt:
	cargo fmt

clean:
	cargo clean

install:
	cargo install --path .
