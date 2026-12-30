set shell := ["bash", "-euo", "pipefail", "-c"]

# Default: check formatting, clippy, and tests
default: check

# Check formatting
fmt-check:
    cargo fmt --all -- --check

# Format code
fmt:
    cargo fmt --all

# Run clippy with strict warnings
lint:
    cargo clippy --all-targets -- -D warnings

# Run all native unit and integration tests
test:
    cargo test --all-targets

# Verify WASM32 compilation (core crate + Cloudflare Worker crate)
wasm-check:
    cargo check --no-default-features --features wasm --target wasm32-unknown-unknown
    cd worker && cargo check --target wasm32-unknown-unknown

# Run Cloudflare Worker JS/protocol tests
worker-test:
    cd worker && npm test

# Run full local CI suite
check: fmt-check lint test wasm-check worker-test
    RUSTDOCFLAGS="-D warnings" cargo doc --no-deps

# Build optimized release binary
build:
    cargo build --release

# Build and install to ~/.local/bin/slack-mcp
install: build
    mkdir -p "$HOME/.local/bin"
    cp target/release/slack-mcp "$HOME/.local/bin/slack-mcp"
    ls -lh "$HOME/.local/bin/slack-mcp"

# Run stdio MCP JSON-RPC smoke test
smoke: build
    printf '%s\n%s\n%s\n' \
      '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"smoke","version":"1.0"}}}' \
      '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
      '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' \
      | SLACK_MCP_XOXP_TOKEN=xoxp-smoke ./target/release/slack-mcp --transport stdio

# Clean build artifacts
clean:
    cargo clean
    cd worker && cargo clean
