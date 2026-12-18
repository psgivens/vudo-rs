# vudo-rs LD_PRELOAD Implementation Plan

**Project:** LD_PRELOAD Secret Protection for vudo-rs  
**Status:** Planning  
**Start Date:** TBD  
**Target Completion:** 5-8 days  
**Reference:** [LD_PRELOAD-PROPOSAL.md](./LD_PRELOAD-PROPOSAL.md)

---

## Executive Summary

Implement LD_PRELOAD-based secret interception to prevent secrets from appearing in `/proc/<pid>/environ`. Uses parent-child Unix socket architecture where vudo parent serves secrets on-demand to the interceptor library loaded into child processes.

**Key Deliverable:** vudo CLI with `--secure` flag that executes tools with secrets invisible to process inspection.

---

## Prerequisites

Before starting implementation, verify:

- [ ] vudo-rs builds successfully: `cargo build`
- [ ] vudo-rs basic functionality works: `cargo run -- --help`
- [ ] Vault CLI is installed and authenticated: `vault status`
- [ ] Test configuration exists: `~/.config/vudo/config.toml`
- [ ] Have a test secret in Vault for validation

### Test Secret Setup

```bash
# Create test secret
vault kv put kv/private/$USER/test/prod token="test-secret-value-123"

# Configure test tool
cat >> ~/.config/vudo/config.toml <<EOF

[tools.test-tool]
vault_path = "kv/private/{username}/test/{env}"
vault_field = "token"
env_var = "TEST_TOKEN"
description = "Test tool for secure mode"
EOF

# Verify traditional mode works
cargo run -- test-tool env | grep TEST_TOKEN
```

---

## Phase 1: Cargo Workspace Setup

**Duration:** 1-2 hours  
**Complexity:** Low  
**Dependencies:** None

### Objectives

- Convert single-package project to Cargo workspace
- Create skeleton for interceptor library
- Verify both packages build successfully

### Tasks

#### 1.1: Create Workspace Root

- [ ] Backup current `Cargo.toml`: `cp Cargo.toml Cargo.toml.backup`
- [ ] Create new workspace `Cargo.toml`:

```toml
[workspace]
resolver = "2"
members = [
    "vudo-cli",
    "vudo-intercept"
]

[workspace.package]
version = "0.2.0"
edition = "2021"
authors = ["Phillip Givens"]
license = "MIT"
repository = "https://git.tmaws.io/Phillip.Givens/vudo-rs"
```

#### 1.2: Move Existing Code to vudo-cli/

- [ ] Create `vudo-cli/` directory: `mkdir -p vudo-cli/src`
- [ ] Move source files: `mv src/* vudo-cli/src/`
- [ ] Move original Cargo.toml: `mv Cargo.toml.backup vudo-cli/Cargo.toml`
- [ ] Update vudo-cli/Cargo.toml:
  - Change `name = "vudo"` to `name = "vudo-cli"`
  - Update `version` to inherit from workspace
  - Add `[[bin]]` section with `name = "vudo"`

#### 1.3: Create Interceptor Package Skeleton

- [ ] Create directory structure:

```bash
mkdir -p vudo-intercept/src
```

- [ ] Create `vudo-intercept/Cargo.toml`:

```toml
[package]
name = "vudo-intercept"
version.workspace = true
edition.workspace = true

[lib]
name = "vudo_env"
crate-type = ["cdylib"]

[dependencies]
libc = "0.2"
lazy_static = "1.4"
```

- [ ] Create `vudo-intercept/src/lib.rs` (minimal):

```rust
// LD_PRELOAD interceptor library for vudo
// This library intercepts getenv() calls to serve secrets from parent process

pub fn init() {
    // Placeholder - implementation in Phase 3
}
```

#### 1.4: Update Project Files

- [ ] Update `.gitignore` if needed (workspace target/)
- [ ] Update any CI/CD configs to build workspace
- [ ] Update CLAUDE.md with new structure

### Validation Checklist

```bash
# 1. Workspace builds
cargo build
# Expected: Both vudo-cli and vudo-intercept compile

# 2. CLI still works
cargo run --bin vudo -- --help
# Expected: Help text displays

# 3. Verify workspace structure
cargo tree
# Expected: Shows workspace with 2 members

# 4. Check binary output
ls -l target/debug/
# Expected: vudo binary exists

# 5. Check library output
ls -l target/debug/libvudo_env.so
# Expected: Shared library exists

# 6. Test CLI functionality unchanged
cargo run --bin vudo -- test-tool env | grep TEST_TOKEN
# Expected: TEST_TOKEN=test-secret-value-123
```

### Deliverables

- [x] Workspace Cargo.toml at project root
- [x] vudo-cli/ package with existing code
- [x] vudo-intercept/ package skeleton
- [x] Both packages build successfully
- [x] CLI functionality unchanged

### Rollback Plan

If validation fails:
```bash
# Restore original structure
rm -rf vudo-cli/ vudo-intercept/
cp Cargo.toml.backup Cargo.toml
```

---

## Phase 2: Socket Server in Parent Process

**Duration:** 4-6 hours  
**Complexity:** Medium  
**Dependencies:** Phase 1 complete

### Objectives

- Implement Unix domain socket server in vudo parent
- Server listens for secret requests from child
- Thread-based architecture for non-blocking operation
- Clean socket lifecycle management

### Tasks

#### 2.1: Create Socket Server Module

- [ ] Create `vudo-cli/src/secure.rs`
- [ ] Implement `SecretServer` struct:
  - Socket path generation: `/tmp/vudo-{pid}.sock`
  - Socket creation and binding
  - Permission setting (0600 - owner only)
  - Secret storage (HashMap in Arc<Mutex<>>)
  - Thread-based listener
  - Cleanup on drop

#### 2.2: Implement Socket Protocol

- [ ] Protocol design (simple text-based):
  - Client sends: `"VAR_NAME\n"`
  - Server responds: `"secret-value"` (no newline)
- [ ] Request handler:
  - Read variable name from socket
  - Lookup in secrets HashMap
  - Write value back to socket
  - Handle connection errors gracefully

#### 2.3: Add Secure Execution Function

- [ ] Create `execute_tool_secure()` in `vudo-cli/src/wrapper.rs`:
  - Create SecretServer instance
  - Start socket listener thread
  - Prepare child environment:
    - Set `LD_PRELOAD=/path/to/libvudo_env.so`
    - Set `VUDO_SOCKET=/tmp/vudo-{pid}.sock`
    - Set `VUDO_INTERCEPT_VARS=VAR1,VAR2,...`
    - Remove actual secrets from environment
  - Spawn child process
  - Wait for completion
  - Clean up (automatic via Drop)

#### 2.4: Find Interceptor Library

- [ ] Implement `find_libvudo_env()` function:
  - Search paths:
    1. `/usr/local/lib/libvudo_env.so`
    2. `/usr/lib/libvudo_env.so`
    3. `./target/release/libvudo_env.so`
    4. `./target/debug/libvudo_env.so`
  - Return error with installation instructions if not found

#### 2.5: Add Debug/Verbose Output

- [ ] Socket path logging
- [ ] Variables being intercepted
- [ ] Command being executed
- [ ] Thread lifecycle events

### Implementation Code Reference

See LD_PRELOAD-PROPOSAL.md Phase 2 sections 314-474 for complete code.

Key functions:
- `SecretServer::new(pid, secrets) -> Result<Self>`
- `SecretServer::serve(&mut self) -> Result<()>`
- `execute_tool_secure(tool, args, secrets, verbose) -> Result<i32>`
- `find_libvudo_env() -> Result<String>`

### Validation Checklist

```bash
# 1. Build with new module
cargo build

# 2. Create test socket client
cat > test_socket_client.rs <<'EOF'
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;

fn main() {
    let socket_path = std::env::args().nth(1).expect("Usage: <socket_path> <var_name>");
    let var_name = std::env::args().nth(2).expect("Usage: <socket_path> <var_name>");
    
    let mut stream = UnixStream::connect(&socket_path).expect("Failed to connect");
    stream.write_all(format!("{}\n", var_name).as_bytes()).expect("Write failed");
    
    let mut response = String::new();
    stream.read_to_string(&mut response).expect("Read failed");
    
    println!("Response: {}", response);
}
EOF

rustc test_socket_client.rs -o test_socket_client

# 3. Test socket server (modify vudo to sleep before executing child)
# Temporarily add: std::thread::sleep(std::time::Duration::from_secs(30));
# after server.serve() in execute_tool_secure()

cargo run --bin vudo -- --secure --verbose test-tool env &
VUDO_PID=$!

sleep 2  # Let server start

# 4. Test socket communication
./test_socket_client /tmp/vudo-$VUDO_PID.sock TEST_TOKEN
# Expected: Response: test-secret-value-123

# 5. Verify socket permissions
ls -l /tmp/vudo-$VUDO_PID.sock
# Expected: srwx------ (0600)

# 6. Clean up
kill $VUDO_PID
rm test_socket_client test_socket_client.rs

# 7. Remove sleep from code
```

### Deliverables

- [x] `vudo-cli/src/secure.rs` - Socket server implementation
- [x] Modified `vudo-cli/src/wrapper.rs` - execute_tool_secure()
- [x] Socket lifecycle management (create, serve, cleanup)
- [x] Thread-based non-blocking listener
- [x] Unit tests for SecretServer

### Success Criteria

- Socket creates successfully with correct permissions
- Socket responds to requests with correct secret values
- Socket cleans up automatically when vudo exits
- No race conditions in thread spawning

---

## Phase 3: LD_PRELOAD Interceptor Library

**Duration:** 1-2 days  
**Complexity:** High (C FFI, unsafe code)  
**Dependencies:** Phase 1 complete

### Objectives

- Intercept `getenv()` calls via LD_PRELOAD
- Forward secret requests to parent via socket
- Cache secrets per-process lifetime
- Fall back to real getenv() for non-secrets

### Tasks

#### 3.1: Implement getenv() Hook

- [ ] Create `vudo-intercept/src/getenv_hook.rs`
- [ ] Implement core functionality:
  - Use `dlsym(RTLD_NEXT, "getenv")` to get real getenv
  - Parse `VUDO_INTERCEPT_VARS` into list
  - Check if requested variable should be intercepted
  - Call real getenv() for non-intercepted variables
  - Forward intercepted variables to socket client

#### 3.2: Implement Socket Client

- [ ] Create `vudo-intercept/src/socket_client.rs`
- [ ] Implement `fetch_secret(socket_path, var_name) -> Result<String>`:
  - Connect to Unix socket at `VUDO_SOCKET` path
  - Send variable name + newline
  - Read response
  - Handle connection errors

#### 3.3: Implement Caching

- [ ] Use `lazy_static!` for cache initialization
- [ ] Cache structure: `Mutex<HashMap<String, CString>>`
- [ ] Cache hit: Return pointer to cached CString
- [ ] Cache miss: Fetch from socket, cache, return pointer
- [ ] Ensure CString lifetime matches process lifetime

#### 3.4: Handle Edge Cases

- [ ] Invalid variable names (null pointer, invalid UTF-8)
- [ ] Socket connection failures (return empty string)
- [ ] Multiple concurrent getenv() calls (Mutex)
- [ ] Variable not in intercept list (call real getenv)
- [ ] Socket not configured (skip interception)

#### 3.5: Configure as cdylib

- [ ] Verify `crate-type = ["cdylib"]` in Cargo.toml
- [ ] Ensure `#[no_mangle]` on getenv function
- [ ] Use `pub unsafe extern "C"` signature
- [ ] Export symbol correctly

#### 3.6: Update Library Entry Point

- [ ] Update `vudo-intercept/src/lib.rs`:
  - Re-export getenv hook
  - Add module documentation
  - Minimal initialization code

### Implementation Code Reference

See LD_PRELOAD-PROPOSAL.md Phase 3 sections 530-661 for complete code.

Key components:
- `getenv(name: *const c_char) -> *mut c_char` - Main hook
- `fetch_secret(socket_path, var_name) -> Result<String>` - Socket client
- `CACHE: Mutex<HashMap<String, CString>>` - Per-process cache
- `INTERCEPT_VARS: Vec<String>` - Variables to intercept
- `SOCKET_PATH: String` - Unix socket path

### Validation Checklist

```bash
# 1. Build interceptor library
cargo build --release -p vudo-intercept

# 2. Verify it's a shared library
file target/release/libvudo_env.so
# Expected: ELF 64-bit LSB shared object

# 3. Check size (should be small)
ls -lh target/release/libvudo_env.so
# Expected: ~300KB-1MB

# 4. Verify getenv symbol is exported
nm -D target/release/libvudo_env.so | grep getenv
# Expected: 00000xxx T getenv

# 5. Check for other expected symbols
nm -D target/release/libvudo_env.so | grep -E '(fetch_secret|INTERCEPT_VARS)'
# Should NOT appear (internal functions, not exported)

# 6. Create simple C test program
cat > test_getenv.c <<'EOF'
#include <stdio.h>
#include <stdlib.h>

int main() {
    printf("Testing getenv() interception:\n");
    printf("HOME=%s\n", getenv("HOME"));
    printf("PATH=%s\n", getenv("PATH"));
    printf("TEST_SECRET=%s\n", getenv("TEST_SECRET"));
    printf("NONEXISTENT=%s\n", getenv("NONEXISTENT"));
    return 0;
}
EOF

gcc test_getenv.c -o test_getenv

# 7. Test LD_PRELOAD loads the library
LD_PRELOAD=./target/release/libvudo_env.so \
  VUDO_INTERCEPT_VARS=TEST_SECRET \
  VUDO_SOCKET=/nonexistent.sock \
  ./test_getenv

# Expected output:
# Testing getenv() interception:
# HOME=/home/user           (from real getenv)
# PATH=/usr/bin:/bin        (from real getenv)
# TEST_SECRET=              (intercepted, socket fails, returns empty)
# NONEXISTENT=              (from real getenv)

# 8. Test with LD_DEBUG to see library loading
LD_DEBUG=libs LD_PRELOAD=./target/release/libvudo_env.so ./test_getenv 2>&1 | grep vudo_env
# Expected: Should show library being loaded

# 9. Clean up
rm test_getenv test_getenv.c

# 10. Test that unintercepted vars work normally
LD_PRELOAD=./target/release/libvudo_env.so \
  VUDO_INTERCEPT_VARS=OTHER_VAR \
  ./target/debug/vudo --help
# Expected: Help text displays normally (no interference)
```

### Deliverables

- [x] `vudo-intercept/src/getenv_hook.rs` - getenv() override
- [x] `vudo-intercept/src/socket_client.rs` - Unix socket client
- [x] `vudo-intercept/src/lib.rs` - Library entry point
- [x] Proper cdylib configuration
- [x] Symbol exports verified
- [x] Unit tests for socket_client
- [x] Integration test with C program

### Success Criteria

- Library loads via LD_PRELOAD without errors
- getenv() is successfully intercepted
- Non-intercepted variables pass through to real getenv()
- Socket client connects and fetches secrets
- Cache reduces redundant socket calls
- No segfaults or memory leaks

### Common Issues & Solutions

| Issue | Symptom | Solution |
|-------|---------|----------|
| getenv not intercepted | Program uses real getenv | Check `#[no_mangle]`, verify symbol export |
| Segfault on getenv | Crash when calling getenv | Check CString lifetime, ensure cache holds CString |
| Library not loaded | LD_PRELOAD ignored | Check library path, verify permissions |
| dlsym fails | Can't find real getenv | Use `libc::dlsym(libc::RTLD_NEXT, ...)` |
| Socket connection fails | Empty values returned | Check VUDO_SOCKET path, verify parent running |

---

## Phase 4: CLI Integration

**Duration:** 2-3 hours  
**Complexity:** Low  
**Dependencies:** Phases 2 and 3 complete

### Objectives

- Add `--secure` flag to CLI
- Add `secure_mode` configuration option
- Wire up secure execution path
- Maintain backward compatibility

### Tasks

#### 4.1: Add CLI Flag

- [ ] Modify `vudo-cli/src/cli.rs`:
  - Add `secure: bool` field with `#[arg(long, short = 's')]`
  - Add `no_secure: bool` field with `#[arg(long)]`
  - Update help text to explain secure mode
  - Add examples to help text

#### 4.2: Add Configuration Option

- [ ] Modify `vudo-cli/src/config.rs`:
  - Add `secure_mode: bool` to `GlobalConfig`
  - Add `#[serde(default)]` attribute
  - Document in example config file

#### 4.3: Implement Mode Selection Logic

- [ ] In `vudo-cli/src/main.rs`:
  - Determine secure mode:
    1. If `--no-secure` → use traditional
    2. If `--secure` → use secure
    3. Else use `config.global.secure_mode`
  - Route to appropriate execution function:
    - `wrapper::execute_tool()` for traditional
    - `wrapper::execute_tool_secure()` for secure

#### 4.4: Add Validation and Warnings

- [ ] Check if libvudo_env.so exists before secure mode
- [ ] Warn if secure mode requested but library not found
- [ ] Detect statically-linked executables (optional)
- [ ] Fallback to traditional mode with warning

#### 4.5: Update --dry-run Mode

- [ ] Show which mode will be used
- [ ] Display socket path that would be created
- [ ] List variables that would be intercepted
- [ ] Show LD_PRELOAD value

#### 4.6: Update Help and Documentation

- [ ] Add `--secure` to help text
- [ ] Add examples of secure mode usage
- [ ] Document configuration option
- [ ] Update README.md

### Implementation Snippet

```rust
// vudo-cli/src/main.rs (excerpt)

let use_secure_mode = if cli.no_secure {
    false
} else if cli.secure {
    true
} else {
    config.global.secure_mode.unwrap_or(false)
};

let exit_code = if use_secure_mode {
    match wrapper::execute_tool_secure(&tool, &args, secrets, cli.verbose) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("Error in secure mode: {}", e);
            eprintln!("Hint: Falling back to traditional mode");
            wrapper::execute_tool(&tool, &args, secrets)?
        }
    }
} else {
    wrapper::execute_tool(&tool, &args, secrets)?
};
```

### Validation Checklist

```bash
# 1. Build complete project
cargo build --release

# 2. Install interceptor library
sudo cp target/release/libvudo_env.so /usr/local/lib/
sudo chmod 644 /usr/local/lib/libvudo_env.so
sudo ldconfig  # Update library cache

# 3. Test help text
cargo run --bin vudo -- --help
# Expected: Shows --secure flag

# 4. Test dry-run shows mode
cargo run --bin vudo -- --secure --dry-run test-tool env
# Expected: Shows "Secure mode: enabled"

# 5. Test secure mode execution
cargo run --bin vudo -- --secure --verbose test-tool env | tee /tmp/secure_output.txt

# Verify in output:
grep "Secret server listening" /tmp/secure_output.txt
grep "LD_PRELOAD" /tmp/secure_output.txt
grep -v "TEST_TOKEN=test-secret" /tmp/secure_output.txt  # Should NOT appear

# 6. Verify secret not in /proc during execution
cargo run --bin vudo -- --secure sleep 30 &
SLEEP_PID=$!

# Check environment
cat /proc/$SLEEP_PID/environ | tr '\0' '\n' | grep TEST_TOKEN
# Expected: No output (secret not in environment)

cat /proc/$SLEEP_PID/environ | tr '\0' '\n' | grep LD_PRELOAD
# Expected: LD_PRELOAD=/usr/local/lib/libvudo_env.so

kill $SLEEP_PID

# 7. Test traditional mode still works
cargo run --bin vudo -- test-tool env | grep TEST_TOKEN
# Expected: TEST_TOKEN=test-secret-value-123

# 8. Test --no-secure overrides config
echo 'secure_mode = true' >> ~/.config/vudo/config.toml
cargo run --bin vudo -- --no-secure test-tool env | grep TEST_TOKEN
# Expected: TEST_TOKEN=test-secret-value-123 (traditional mode)

# 9. Test config-based secure mode
cargo run --bin vudo -- test-tool env | tee /tmp/config_output.txt
grep "Secret server listening" /tmp/config_output.txt || echo "Config mode works"

# 10. Clean up test config
sed -i '/secure_mode/d' ~/.config/vudo/config.toml
```

### Deliverables

- [x] Modified `vudo-cli/src/cli.rs` - CLI flags
- [x] Modified `vudo-cli/src/config.rs` - Config option
- [x] Modified `vudo-cli/src/main.rs` - Mode selection logic
- [x] Updated help text and documentation
- [x] Error handling and fallback logic

### Success Criteria

- `--secure` flag enables secure mode
- `--no-secure` flag disables secure mode
- `config.toml` `secure_mode` option works
- Traditional mode unaffected
- Clear error messages if library missing
- Dry-run accurately reflects mode selection

---

## Phase 5: Testing and Documentation

**Duration:** 4-6 hours  
**Complexity:** Medium  
**Dependencies:** All previous phases complete

### Objectives

- Comprehensive integration testing
- Security validation
- Performance benchmarking
- Complete documentation
- Prepare for release

### Tasks

#### 5.1: Integration Tests

- [ ] Create `vudo-cli/tests/secure_mode.rs`
- [ ] Test cases:
  - Secret not visible in `/proc/<pid>/environ`
  - Real tool execution works (glab, jira)
  - Multiple tools in one invocation
  - Environment variable passthrough
  - Error handling (missing library, socket failure)
  - Fallback to traditional mode

#### 5.2: Unit Tests

- [ ] Test `SecretServer` lifecycle
- [ ] Test socket protocol
- [ ] Test variable name parsing
- [ ] Test cache functionality
- [ ] Test getenv() fallback logic

#### 5.3: Security Validation

- [ ] Create security validation script
- [ ] Tests:
  - Secrets not in `ps eww` output
  - Secrets not in `/proc/<pid>/environ`
  - Secrets not in core dumps (if possible)
  - Socket has correct permissions (0600)
  - Only owner can read socket
  - Socket cleaned up on exit

#### 5.4: Performance Benchmarking

- [ ] Install `hyperfine`: `cargo install hyperfine`
- [ ] Benchmark tests:
  - Traditional mode vs secure mode
  - First getenv() call (socket) vs cached calls
  - Overhead of LD_PRELOAD loading
  - Multiple secret fetches

#### 5.5: Documentation

- [ ] Create `SECURE-MODE.md` user guide:
  - What is secure mode
  - How to enable
  - How to verify it's working
  - Troubleshooting
  - Limitations
- [ ] Update `README.md`:
  - Add secure mode section
  - Installation instructions for library
  - Configuration examples
- [ ] Update `CLAUDE.md`:
  - Document new architecture
  - Add implementation notes
- [ ] Create example config with secure mode

#### 5.6: Compatibility Testing

- [ ] Test with common tools:
  - glab (GitLab CLI)
  - jira (Jira CLI)
  - gh (GitHub CLI)
  - aws (AWS CLI)
  - kubectl (Kubernetes CLI)
- [ ] Test on different Linux distributions (if applicable)
- [ ] Document incompatibilities

### Test Implementation Examples

```rust
// vudo-cli/tests/secure_mode.rs

#[test]
fn test_secret_not_in_proc_environ() {
    let mut child = Command::new("target/release/vudo")
        .args(&["--secure", "sleep", "5"])
        .spawn()
        .expect("Failed to spawn");
    
    // Give it time to start
    std::thread::sleep(std::time::Duration::from_secs(1));
    
    // Read environment
    let environ_path = format!("/proc/{}/environ", child.id());
    let environ = std::fs::read_to_string(&environ_path)
        .expect("Failed to read environ");
    
    // Verify secret variables not present
    assert!(!environ.contains("TEST_TOKEN"));
    assert!(!environ.contains("test-secret-value"));
    
    child.kill().expect("Failed to kill child");
}

#[test]
fn test_tool_execution_works() {
    let output = Command::new("target/release/vudo")
        .args(&["--secure", "test-tool", "env"])
        .output()
        .expect("Failed to execute");
    
    assert!(output.status.success());
    
    // The tool should receive the secret via getenv()
    // but it shouldn't appear in the environment listing
    let stdout = String::from_utf8_lossy(&output.stdout);
    
    // LD_PRELOAD should be set
    assert!(stdout.contains("LD_PRELOAD"));
    
    // But the actual secret shouldn't be in the environment
    assert!(!stdout.contains("TEST_TOKEN=test-secret-value"));
}

#[test]
fn test_traditional_mode_unchanged() {
    let output = Command::new("target/release/vudo")
        .args(&["test-tool", "env"])
        .output()
        .expect("Failed to execute");
    
    assert!(output.status.success());
    
    let stdout = String::from_utf8_lossy(&output.stdout);
    
    // In traditional mode, secret IS in environment
    assert!(stdout.contains("TEST_TOKEN=test-secret-value"));
}
```

### Security Validation Script

```bash
#!/bin/bash
# scripts/validate_security.sh

set -e

echo "=== Security Validation for vudo Secure Mode ==="

# 1. Build and install
echo "Building vudo..."
cargo build --release
sudo cp target/release/libvudo_env.so /usr/local/lib/
sudo chmod 644 /usr/local/lib/libvudo_env.so
sudo ldconfig

# 2. Start a long-running process in secure mode
echo "Starting test process..."
target/release/vudo --secure sleep 60 &
TEST_PID=$!
CHILD_PID=$(pgrep -P $TEST_PID sleep)

sleep 2

# 3. Check /proc/environ
echo "Checking /proc/$CHILD_PID/environ..."
if cat /proc/$CHILD_PID/environ | tr '\0' '\n' | grep -q "TEST_TOKEN="; then
    echo "❌ FAIL: Secret found in /proc/environ"
    kill $TEST_PID
    exit 1
else
    echo "✅ PASS: Secret not in /proc/environ"
fi

# 4. Check ps output
echo "Checking ps output..."
if ps eww $CHILD_PID | grep -q "test-secret"; then
    echo "❌ FAIL: Secret found in ps output"
    kill $TEST_PID
    exit 1
else
    echo "✅ PASS: Secret not in ps output"
fi

# 5. Check LD_PRELOAD is set
echo "Checking LD_PRELOAD..."
if cat /proc/$CHILD_PID/environ | tr '\0' '\n' | grep -q "LD_PRELOAD.*libvudo_env"; then
    echo "✅ PASS: LD_PRELOAD correctly set"
else
    echo "❌ FAIL: LD_PRELOAD not set"
    kill $TEST_PID
    exit 1
fi

# 6. Check socket exists and has correct permissions
echo "Checking socket..."
SOCKET_PATH="/tmp/vudo-$TEST_PID.sock"
if [ -S "$SOCKET_PATH" ]; then
    PERMS=$(stat -c %a "$SOCKET_PATH")
    if [ "$PERMS" = "600" ]; then
        echo "✅ PASS: Socket has correct permissions (600)"
    else
        echo "❌ FAIL: Socket has wrong permissions ($PERMS)"
        kill $TEST_PID
        exit 1
    fi
else
    echo "❌ FAIL: Socket not found"
    kill $TEST_PID
    exit 1
fi

# Clean up
kill $TEST_PID
wait $TEST_PID 2>/dev/null || true

echo ""
echo "=== All security checks passed! ==="
```

### Performance Benchmarking

```bash
# Install hyperfine
cargo install hyperfine

# Benchmark: Traditional vs Secure mode
hyperfine --warmup 3 --runs 10 \
  --export-markdown benchmark_results.md \
  'target/release/vudo test-tool env' \
  'target/release/vudo --secure test-tool env'

# Expected result: <5ms difference

# Benchmark: Real tool usage
hyperfine --warmup 2 --runs 5 \
  'target/release/vudo glab repo list' \
  'target/release/vudo --secure glab repo list'

# Expected result: <10ms difference
```

### Validation Checklist

```bash
# 1. Run all tests
cargo test --workspace
# Expected: All tests pass

# 2. Run integration tests
cargo test --test secure_mode -- --nocapture
# Expected: All integration tests pass

# 3. Run security validation
chmod +x scripts/validate_security.sh
./scripts/validate_security.sh
# Expected: All security checks pass

# 4. Run performance benchmarks
hyperfine --warmup 3 \
  'target/release/vudo test-tool env' \
  'target/release/vudo --secure test-tool env'
# Expected: Secure mode adds <5ms overhead

# 5. Test with real tools
for tool in glab jira gh; do
  echo "Testing $tool..."
  target/release/vudo --secure $tool --version 2>/dev/null || echo "$tool not installed"
done

# 6. Run clippy
cargo clippy --workspace -- -D warnings
# Expected: No warnings

# 7. Check formatting
cargo fmt --check
# Expected: All files formatted

# 8. Build documentation
cargo doc --workspace --no-deps
# Expected: Documentation builds without warnings

# 9. Verify library installation
ldconfig -p | grep libvudo_env
# Expected: Shows library in cache

# 10. Test installation from scratch
./scripts/install.sh  # If created
target/release/vudo --secure --version
```

### Deliverables

- [x] Integration tests in `vudo-cli/tests/`
- [x] Security validation script
- [x] Performance benchmarks
- [x] `SECURE-MODE.md` user guide
- [x] Updated `README.md`
- [x] Updated `CLAUDE.md`
- [x] Example configuration files
- [x] Installation script (optional)

### Success Criteria

- All tests pass with no warnings
- Security validation confirms secrets are protected
- Performance overhead <5ms for typical operations
- Documentation is complete and accurate
- Installation process is documented
- Clippy and rustfmt pass

---

## Post-Implementation Tasks

### Release Preparation

- [ ] Update version in workspace Cargo.toml
- [ ] Create CHANGELOG.md entry
- [ ] Tag release: `git tag v0.2.0`
- [ ] Build release artifacts
- [ ] Test installation on clean system

### Documentation Publication

- [ ] Update repository README
- [ ] Create usage examples
- [ ] Document migration from v0.1.x
- [ ] Create troubleshooting guide

### Communication

- [ ] Notify users of new feature
- [ ] Share security benefits
- [ ] Provide migration guide
- [ ] Document known limitations

---

## Rollback Strategy

If major issues are discovered post-implementation:

### Immediate Rollback

```bash
# 1. Disable secure mode in config
echo 'secure_mode = false' >> ~/.config/vudo/config.toml

# 2. Or use --no-secure flag
alias vudo='vudo --no-secure'

# 3. Or revert to previous version
git checkout v0.1.0
cargo build --release
```

### Incremental Rollback

- Phase 4 issues → Remove CLI integration, keep library
- Phase 3 issues → Disable interceptor, use Phase 2 code for testing
- Phase 2 issues → Fall back to traditional mode
- Phase 1 issues → Revert to single-package structure

---

## Timeline Summary

| Phase | Duration | Start | End |
|-------|----------|-------|-----|
| Phase 1: Workspace | 1-2 hours | Day 1 | Day 1 |
| Phase 2: Socket Server | 4-6 hours | Day 1-2 | Day 2 |
| Phase 3: Interceptor | 1-2 days | Day 2-3 | Day 4 |
| Phase 4: Integration | 2-3 hours | Day 4-5 | Day 5 |
| Phase 5: Testing | 4-6 hours | Day 5 | Day 6 |
| **Total** | **5-8 days** | | |

---

## Risk Assessment

| Risk | Probability | Impact | Mitigation |
|------|-------------|--------|------------|
| LD_PRELOAD doesn't work | Low | High | Test early with simple C program |
| Socket permission issues | Medium | Medium | Extensive testing in Phase 2 |
| Performance degradation | Low | Medium | Benchmark in Phase 5 |
| Static binary incompatibility | Medium | Low | Detect and fall back to traditional |
| Thread synchronization bugs | Medium | High | Careful Mutex usage, testing |
| Memory leaks in interceptor | Low | Medium | Valgrind testing |
| Library not found at runtime | High | Low | Clear error messages, install docs |

---

## Success Metrics

- ✅ Secrets not visible in `/proc/<pid>/environ`
- ✅ Performance overhead <5ms
- ✅ All existing functionality preserved
- ✅ Zero breaking changes
- ✅ Clear documentation
- ✅ Easy to enable/disable
- ✅ Works with common CLI tools (glab, jira, gh)

---

## Notes and Observations

### Implementation Notes

- Keep detailed notes during implementation
- Document any deviations from plan
- Record workarounds for edge cases
- Track time spent per phase

### Lessons Learned

_To be filled during implementation_

---

## Approval

- [ ] Technical approach reviewed
- [ ] Security considerations understood
- [ ] Timeline acceptable
- [ ] Resources allocated
- [ ] Ready to begin implementation

**Approved by:** _________________  
**Date:** _________________

---

**Document Status:** Ready for Implementation  
**Last Updated:** 2026-06-17  
**Version:** 1.0
