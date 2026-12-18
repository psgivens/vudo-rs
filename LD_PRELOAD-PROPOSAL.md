# LD_PRELOAD Secret Protection for vudo-rs

## Executive Summary

This proposal outlines an enhancement to vudo-rs that uses **LD_PRELOAD interception** to protect secrets from memory inspection. Instead of passing secrets via environment variables (visible in `/proc/<pid>/environ`), this approach intercepts `getenv()` calls and serves secrets directly from the parent vudo process via Unix domain socket.

**Key Benefits:**
- ✅ Secrets never appear in `/proc/<pid>/environ`
- ✅ Secrets invisible to `ps eww` and similar tools
- ✅ Zero modifications to third-party tools (GitLab CLI, Jira CLI, etc.)
- ✅ No daemon needed - vudo parent serves secrets directly
- ✅ Simple parent-child socket communication
- ✅ Shared Rust code between CLI and interceptor
- ✅ Defense-in-depth against memory inspection

**Architecture (Simplified - No Daemon!):**
```
┌─────────────────────────────────────────┐
│  vudo (parent process)                  │
│  - Fetches secrets from Vault           │
│  - Creates Unix socket                  │
│  - Spawns thread to serve secrets       │
│  - Spawns child with LD_PRELOAD         │
└─────────────────┬───────────────────────┘
                  │
                  │ spawns
                  ▼
         ┌────────────────┐
         │  glab/jira     │
         │  (child)       │
         └────────┬───────┘
                  │
                  │ getenv("GITLAB_TOKEN")
                  ▼
         ┌────────────────────┐
         │  LD_PRELOAD        │
         │  libvudo_env.so    │
         └────────┬───────────┘
                  │
                  │ Unix socket request
                  │
                  ▼
         ┌────────────────────┐
         │  vudo (parent)     │
         │  Returns secret    │
         └────────────────────┘
```

## Getting Started with Implementation

### Prerequisites

Before starting, ensure:

1. **vudo-rs builds and works:**
   ```bash
   cd ~/repos/vudo-rs
   cargo build
   cargo run -- --help
   ```

2. **Test current functionality:**
   ```bash
   # Store a test secret in Vault
   vault kv put kv/private/$USER/test/prod token="test-value"
   
   # Configure vudo
   cat >> ~/.config/vudo/config.toml <<EOF
   [tools.test-tool]
   vault_path = "kv/private/{username}/test/{env}"
   vault_field = "token"
   env_var = "TEST_TOKEN"
   EOF
   
   # Test that vudo works (traditional mode)
   cargo run -- test-tool env | grep TEST_TOKEN
   # Should show: TEST_TOKEN=test-value
   ```

3. **Install build dependencies:**
   ```bash
   # For Unix socket support (should already be available)
   # No additional deps needed - std::os::unix is in stdlib
   ```

### Quick Start Guide

**"I want to implement this feature. Where do I start?"**

1. **Read this entire document first** - Understand the architecture
2. **Start with Phase 1** (Cargo workspace) - Takes 1-2 hours
3. **Then Phase 2** (Socket server in parent) - Can test independently
4. **Then Phase 3** (LD_PRELOAD interceptor) - Can test with dummy parent
5. **Phase 4** (CLI integration) - Ties it together
6. **Phase 5** (Testing) - Verify it works end-to-end

**After each phase, there's a validation step to test in isolation.**

### File Roadmap

**Existing files you'll modify:**
- `Cargo.toml` - Convert to workspace
- `src/wrapper.rs` - Add `execute_tool_secure()` function
- `src/cli.rs` - Add `--secure` flag
- `src/config.rs` - Add `secure_mode` option

**New files you'll create:**
- `vudo-cli/src/secure.rs` - Socket server implementation
- `vudo-intercept/Cargo.toml` - Interceptor package
- `vudo-intercept/src/lib.rs` - Entry point
- `vudo-intercept/src/getenv_hook.rs` - getenv() override
- `vudo-intercept/src/socket_client.rs` - Connect to parent

### Validation Checklist

After completing implementation, verify:

- [ ] Both `vudo` and `libvudo_env.so` build successfully
- [ ] `vudo --secure env` shows interceptor is loaded
- [ ] Secrets don't appear in `/proc/<pid>/environ`
- [ ] `vudo --secure glab repo list` works (if you have glab + token)
- [ ] Traditional mode still works: `vudo glab repo list`
- [ ] `--dry-run` shows correct paths and variables

### Estimated Timeline

- **Phase 1:** 1-2 hours (workspace setup)
- **Phase 2:** 4-6 hours (socket server)
- **Phase 3:** 1-2 days (LD_PRELOAD interceptor - the hard part)
- **Phase 4:** 2-3 hours (CLI integration)
- **Phase 5:** 4-6 hours (testing)

**Total: ~5-8 days of focused work**

### When You Get Stuck

**Common issues and solutions:**

1. **"LD_PRELOAD not working"**
   - Check: `ldd $(which glab)` - Should show "dynamically linked"
   - Check: `echo $LD_PRELOAD` - Should show path to libvudo_env.so
   - Check: Library permissions: `ls -l /usr/local/lib/libvudo_env.so`

2. **"Socket connection refused"**
   - Check: Socket path exists: `ls -l /tmp/vudo-*.sock`
   - Check: Parent process still running
   - Add debug prints in both parent and interceptor

3. **"getenv() not intercepted"**
   - Check: Library is built as cdylib: `file target/release/libvudo_env.so`
   - Check: Symbol is exported: `nm -D target/release/libvudo_env.so | grep getenv`
   - Test with simple C program first (see Phase 3)

### Ready to Start?

👉 **Begin with [Phase 1: Cargo Workspace Setup](#phase-1-cargo-workspace-setup-day-1)**

---

## Problem Statement

### Current vudo-rs Architecture

vudo-rs currently fetches secrets from Vault and passes them to tools via environment variables:

```bash
# Current approach
vudo glab repo list
# Internally: GITLAB_TOKEN=<secret> glab repo list
```

**Security Limitations:**
1. **Environment variables are visible** to any process with appropriate permissions:
   ```bash
   cat /proc/<pid>/environ          # Readable by process owner + root
   ps eww <pid>                     # Shows environment
   strings /proc/<pid>/environ      # Extract values
   ```

2. **Root can always inspect** process memory and environment variables

3. **Accidental exposure** through logs, core dumps, or debugging tools

### Attack Scenarios

**Scenario 1: Compromised system with root access**
- Attacker gains root on developer workstation
- Runs `ps eww` or reads `/proc/*/environ` to harvest tokens
- Collects GitLab, Jira, AWS credentials from running processes

**Scenario 2: Core dump exposure**
- Application crashes and generates core dump
- Core dump contains environment variables with secrets
- Core dump stored on disk or sent to crash reporting service

**Scenario 3: Debugging session leak**
- Developer attaches `strace` or `gdb` to troubleshoot
- Environment variables visible in debug output
- Debug logs accidentally committed or shared

## Proposed Solution: Parent-Child Socket Architecture

### Why No Daemon?

**Key insight:** vudo is already the parent process of glab/jira, so it can serve secrets directly! No need for a separate daemon.

**Advantages:**
- ✅ No daemon lifecycle management (start/stop/status)
- ✅ No auto-start logic needed
- ✅ No cache invalidation complexity
- ✅ Automatic cleanup when vudo exits
- ✅ Simpler code (~50% less than daemon approach)
- ✅ Better security (only child can connect)

### Architecture Components

**1. vudo Parent Process (Rust)**
- Fetches secrets from Vault (existing code)
- Creates Unix socket: `/tmp/vudo-<PID>.sock`
- Spawns thread to listen on socket
- Spawns child process with `LD_PRELOAD`
- Serves secrets to child on-demand
- Cleans up socket on exit

**2. LD_PRELOAD Interceptor (Rust cdylib)**
- Shared library: `libvudo_env.so`
- Intercepts `getenv()` calls
- For secrets: connects to parent socket
- For normal vars: calls real `getenv()`
- Caches secrets per-process lifetime

**3. Protocol (Simple Text)**
```
Child → Parent: "GITLAB_TOKEN\n"
Parent → Child: "glpat-xxxxxxxxxxxxxxxxxxxx\n"
```

## Implementation Plan

### Phase 1: Cargo Workspace Setup (Day 1)

**Restructure project as workspace:**

```toml
# Cargo.toml (workspace root)
[workspace]
members = [
    "vudo-cli",       # Main CLI (existing code)
    "vudo-intercept"  # LD_PRELOAD library (new)
]
```

**New structure:**
```
vudo-rs/
├── Cargo.toml                    # Workspace root
├── vudo-cli/
│   ├── Cargo.toml
│   └── src/
│       ├── main.rs
│       ├── cli.rs
│       ├── config.rs
│       ├── vault.rs
│       ├── wrapper.rs
│       ├── secure.rs             # NEW: Secure mode socket server
│       └── exceptions.rs
├── vudo-intercept/
│   ├── Cargo.toml
│   ├── build.rs                  # Build script for cdylib
│   └── src/
│       ├── lib.rs                # NEW: LD_PRELOAD interceptor
│       ├── getenv_hook.rs        # NEW: getenv() override
│       └── socket_client.rs      # NEW: Connect to parent
└── target/
    └── release/
        ├── vudo                  # CLI binary
        └── libvudo_env.so        # LD_PRELOAD library
```

**Deliverables:**
- [ ] Workspace Cargo.toml
- [ ] Move existing code to `vudo-cli/`
- [ ] Create `vudo-intercept/` skeleton
- [ ] Verify both build successfully

**✅ Phase 1 Validation:**

```bash
# 1. Build both packages
cargo build
# Should see: Compiling vudo-cli, Compiling vudo-intercept

# 2. Verify CLI still works
cargo run --bin vudo -- --help
# Should show help text

# 3. Check workspace structure
cargo tree
# Should show both packages in workspace

# 4. Verify interceptor builds (even if empty)
ls -l target/debug/libvudo_env.so
# Should exist
```

**If validation fails:** Fix workspace structure before proceeding to Phase 2

---

### Phase 2: Socket Server in vudo Parent (Days 2-3)

**File: `vudo-cli/src/secure.rs`**

```rust
use std::collections::HashMap;
use std::os::unix::net::UnixListener;
use std::sync::{Arc, Mutex};
use std::thread;
use std::io::{Read, Write};

pub struct SecretServer {
    socket_path: String,
    secrets: Arc<Mutex<HashMap<String, String>>>,
    listener: Option<UnixListener>,
}

impl SecretServer {
    pub fn new(pid: u32, secrets: HashMap<String, String>) -> Result<Self, std::io::Error> {
        let socket_path = format!("/tmp/vudo-{}.sock", pid);
        
        // Remove old socket if exists
        let _ = std::fs::remove_file(&socket_path);
        
        let listener = UnixListener::bind(&socket_path)?;
        
        // Set socket permissions (owner-only)
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&socket_path)?.permissions();
        perms.set_mode(0o600);
        std::fs::set_permissions(&socket_path, perms)?;
        
        Ok(SecretServer {
            socket_path,
            secrets: Arc::new(Mutex::new(secrets)),
            listener: Some(listener),
        })
    }
    
    pub fn socket_path(&self) -> &str {
        &self.socket_path
    }
    
    pub fn serve(&mut self) -> Result<(), std::io::Error> {
        let listener = self.listener.take().expect("Listener already taken");
        let secrets = Arc::clone(&self.secrets);
        
        thread::spawn(move || {
            for stream in listener.incoming() {
                match stream {
                    Ok(mut stream) => {
                        let mut buffer = [0u8; 1024];
                        match stream.read(&mut buffer) {
                            Ok(n) => {
                                let var_name = String::from_utf8_lossy(&buffer[..n])
                                    .trim()
                                    .to_string();
                                
                                let secrets = secrets.lock().unwrap();
                                let value = secrets.get(&var_name)
                                    .map(|s| s.as_str())
                                    .unwrap_or("");
                                
                                let _ = stream.write_all(value.as_bytes());
                            }
                            Err(_) => continue,
                        }
                    }
                    Err(_) => break,
                }
            }
        });
        
        Ok(())
    }
}

impl Drop for SecretServer {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.socket_path);
    }
}
```

**File: `vudo-cli/src/wrapper.rs` (modifications)**

```rust
use crate::secure::SecretServer;

pub fn execute_tool_secure(
    tool: &str,
    args: &[String],
    secrets: HashMap<String, String>,
    verbose: bool,
) -> Result<i32, Box<dyn std::error::Error>> {
    let pid = std::process::id();
    
    // 1. Create and start secret server
    let mut server = SecretServer::new(pid, secrets.clone())?;
    let socket_path = server.socket_path().to_string();
    server.serve()?;
    
    if verbose {
        eprintln!("[DEBUG] Secret server listening on {}", socket_path);
    }
    
    // 2. Prepare environment for child
    let mut env_vars = std::env::vars().collect::<HashMap<_, _>>();
    
    // Set LD_PRELOAD
    let lib_path = find_libvudo_env()?;
    env_vars.insert("LD_PRELOAD".to_string(), lib_path);
    
    // Tell interceptor where to connect
    env_vars.insert("VUDO_SOCKET".to_string(), socket_path);
    
    // Tell interceptor which variables to intercept
    let intercept_vars = secrets.keys()
        .map(|k| k.as_str())
        .collect::<Vec<_>>()
        .join(",");
    env_vars.insert("VUDO_INTERCEPT_VARS".to_string(), intercept_vars);
    
    // Remove original secrets from environment
    for key in secrets.keys() {
        env_vars.remove(key);
    }
    
    if verbose {
        eprintln!("[DEBUG] Intercepting: {}", secrets.keys()
            .map(|k| k.as_str())
            .collect::<Vec<_>>()
            .join(", "));
        eprintln!("[DEBUG] Executing: {} {}", tool, args.join(" "));
    }
    
    // 3. Spawn child process
    let status = std::process::Command::new(tool)
        .args(args)
        .envs(env_vars)
        .status()?;
    
    // 4. Server drops here, cleaning up socket
    
    Ok(status.code().unwrap_or(1))
}

fn find_libvudo_env() -> Result<String, Box<dyn std::error::Error>> {
    // Try standard locations
    let candidates = [
        "/usr/local/lib/libvudo_env.so",
        "/usr/lib/libvudo_env.so",
        "./target/release/libvudo_env.so",
        "./libvudo_env.so",
    ];
    
    for path in &candidates {
        if std::path::Path::new(path).exists() {
            return Ok(path.to_string());
        }
    }
    
    Err("libvudo_env.so not found. Run: cargo build --release".into())
}
```

**Deliverables:**
- [ ] `secure.rs` - Socket server implementation
- [ ] Modify `wrapper.rs` - Add `execute_tool_secure()` function
- [ ] Add `--secure` flag to CLI
- [ ] Unit tests for socket server

**✅ Phase 2 Validation:**

Test the socket server independently without LD_PRELOAD:

```bash
# 1. Create a test client in Rust
cat > test_socket_client.rs <<'EOF'
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;

fn main() {
    let socket_path = std::env::args().nth(1).expect("Usage: test_client <socket_path>");
    let var_name = std::env::args().nth(2).expect("Usage: test_client <socket_path> <var_name>");
    
    let mut stream = UnixStream::connect(&socket_path).expect("Failed to connect");
    stream.write_all(var_name.as_bytes()).expect("Failed to write");
    stream.write_all(b"\n").expect("Failed to write newline");
    
    let mut response = String::new();
    stream.read_to_string(&mut response).expect("Failed to read");
    
    println!("Got: {}", response);
}
EOF

rustc test_socket_client.rs -o test_socket_client

# 2. Modify vudo to print socket path and keep running
# Add a sleep or wait in execute_tool_secure() temporarily

# 3. In terminal 1: Run vudo (it will create socket and wait)
cargo run --bin vudo -- --secure --verbose test-tool env &
VUDO_PID=$!

# 4. In terminal 2: Test socket with our client
./test_socket_client /tmp/vudo-$VUDO_PID.sock TEST_TOKEN
# Should print the test token value

# 5. Clean up
kill $VUDO_PID
rm test_socket_client test_socket_client.rs
```

**If validation fails:** Debug socket creation, permissions, or thread spawning before Phase 3

---

### Phase 3: LD_PRELOAD Interceptor (Days 4-6)

**File: `vudo-intercept/Cargo.toml`**

```toml
[package]
name = "vudo-intercept"
version = "0.1.0"
edition = "2021"

[lib]
name = "vudo_env"
crate-type = ["cdylib"]

[dependencies]
libc = "0.2"
lazy_static = "1.4"
```

**File: `vudo-intercept/src/lib.rs`**

```rust
mod getenv_hook;
mod socket_client;

// Re-export the hooked getenv
pub use getenv_hook::getenv;
```

**File: `vudo-intercept/src/getenv_hook.rs`**

```rust
use lazy_static::lazy_static;
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::sync::Mutex;

lazy_static! {
    static ref CACHE: Mutex<HashMap<String, CString>> = Mutex::new(HashMap::new());
    static ref INTERCEPT_VARS: Vec<String> = load_intercept_vars();
    static ref SOCKET_PATH: String = load_socket_path();
}

fn load_intercept_vars() -> Vec<String> {
    std::env::var("VUDO_INTERCEPT_VARS")
        .unwrap_or_default()
        .split(',')
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect()
}

fn load_socket_path() -> String {
    std::env::var("VUDO_SOCKET").unwrap_or_default()
}

fn should_intercept(name: &str) -> bool {
    INTERCEPT_VARS.iter().any(|v| v == name)
}

#[no_mangle]
pub unsafe extern "C" fn getenv(name: *const c_char) -> *mut c_char {
    // Get the real getenv function
    type GetenvFn = unsafe extern "C" fn(*const c_char) -> *mut c_char;
    static mut REAL_GETENV: Option<GetenvFn> = None;
    
    if REAL_GETENV.is_none() {
        let sym = libc::dlsym(libc::RTLD_NEXT, b"getenv\0".as_ptr() as *const _);
        REAL_GETENV = Some(std::mem::transmute(sym));
    }
    
    // Convert to Rust string
    let name_cstr = CStr::from_ptr(name);
    let name_str = match name_cstr.to_str() {
        Ok(s) => s,
        Err(_) => return REAL_GETENV.unwrap()(name),
    };
    
    // Check if we should intercept this variable
    if !should_intercept(name_str) {
        return REAL_GETENV.unwrap()(name);
    }
    
    // Check cache first
    let mut cache = CACHE.lock().unwrap();
    if let Some(cached) = cache.get(name_str) {
        return cached.as_ptr() as *mut c_char;
    }
    
    // Fetch from parent via socket
    match crate::socket_client::fetch_secret(&SOCKET_PATH, name_str) {
        Ok(value) => {
            // Convert to CString and cache it
            match CString::new(value) {
                Ok(c_value) => {
                    let ptr = c_value.as_ptr() as *mut c_char;
                    cache.insert(name_str.to_string(), c_value);
                    ptr
                }
                Err(_) => REAL_GETENV.unwrap()(name),
            }
        }
        Err(_) => {
            // Fallback to real getenv if socket fails
            REAL_GETENV.unwrap()(name)
        }
    }
}
```

**File: `vudo-intercept/src/socket_client.rs`**

```rust
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;

pub fn fetch_secret(socket_path: &str, var_name: &str) -> Result<String, std::io::Error> {
    // Connect to parent vudo process
    let mut stream = UnixStream::connect(socket_path)?;
    
    // Send variable name
    stream.write_all(var_name.as_bytes())?;
    stream.write_all(b"\n")?;
    
    // Read response
    let mut buffer = Vec::new();
    stream.read_to_end(&mut buffer)?;
    
    String::from_utf8(buffer)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}
```

**Deliverables:**
- [ ] `getenv_hook.rs` - getenv() interception
- [ ] `socket_client.rs` - Unix socket client
- [ ] Build as cdylib (shared library)
- [ ] Test with simple C program

**✅ Phase 3 Validation:**

Test the interceptor independently before integrating with vudo:

```bash
# 1. Build the interceptor library
cargo build --release
ls -lh target/release/libvudo_env.so
# Should be ~500KB-1MB

# 2. Check it's a shared library with getenv export
file target/release/libvudo_env.so
# Should show: ELF 64-bit LSB shared object

nm -D target/release/libvudo_env.so | grep getenv
# Should show: 00000xxx T getenv

# 3. Create a simple C test program
cat > test_getenv.c <<'EOF'
#include <stdio.h>
#include <stdlib.h>

int main() {
    printf("HOME=%s\n", getenv("HOME"));
    printf("PATH=%s\n", getenv("PATH"));
    printf("TEST_SECRET=%s\n", getenv("TEST_SECRET"));
    return 0;
}
EOF

gcc test_getenv.c -o test_getenv

# 4. Create a mock socket server in another terminal
# (Or use the test_socket_client from Phase 2 in reverse)
# For now, test that LD_PRELOAD loads:

LD_PRELOAD=./target/release/libvudo_env.so \
  VUDO_INTERCEPT_VARS=TEST_SECRET \
  VUDO_SOCKET=/nonexistent.sock \
  ./test_getenv

# Expected output:
# HOME=/home/user (from real getenv)
# PATH=/usr/bin:/bin (from real getenv)
# TEST_SECRET= (intercepted but socket fails, returns empty)

# 5. If you see the output above, interception works!

# 6. Clean up
rm test_getenv test_getenv.c
```

**If validation fails:**
- Check `crate-type = ["cdylib"]` in Cargo.toml
- Verify `#[no_mangle]` on getenv function
- Check `lazy_static` initialization doesn't panic
- Add debug prints to verify interception logic

---

### Phase 4: CLI Integration (Day 7)

**File: `vudo-cli/src/cli.rs` (modifications)**

```rust
#[derive(Parser)]
#[command(name = "vudo")]
#[command(about = "Vault User Do - Execute CLI tools with secrets from Vault")]
pub struct Cli {
    /// Use secure mode (LD_PRELOAD interception)
    #[arg(long, short = 's')]
    pub secure: bool,
    
    // ... existing fields ...
}
```

**File: `vudo-cli/src/config.rs` (modifications)**

```rust
#[derive(Debug, Deserialize)]
pub struct GlobalConfig {
    pub vault_user: Option<String>,
    pub vault_addr: Option<String>,
    pub default_env: Option<String>,
    
    /// Enable secure mode by default
    #[serde(default)]
    pub secure_mode: bool,
}
```

**Deliverables:**
- [ ] Add `--secure` flag to CLI
- [ ] Add `secure_mode` config option
- [ ] Route to `execute_tool_secure()` when enabled
- [ ] Update help text

**✅ Phase 4 Validation:**

Test end-to-end integration:

```bash
# 1. Build everything
cargo build --release

# 2. Install interceptor library
sudo cp target/release/libvudo_env.so /usr/local/lib/
sudo chmod 644 /usr/local/lib/libvudo_env.so

# 3. Test with env command (simple test)
target/release/vudo --secure --verbose env > /tmp/env_output.txt

# Check that:
# - Socket was created: Look for "[DEBUG] Secret server listening on..."
# - LD_PRELOAD was set in output: grep LD_PRELOAD /tmp/env_output.txt
# - Secret vars are NOT in output: grep -i token /tmp/env_output.txt

# 4. Test secret doesn't appear in /proc
target/release/vudo --secure sleep 30 &
SLEEP_PID=$!
cat /proc/$SLEEP_PID/environ | tr '\0' '\n' | grep -i token
# Should show NOTHING

kill $SLEEP_PID

# 5. Test with real tool (if you have glab + token configured)
target/release/vudo --secure glab repo list
# Should work normally

# 6. Test traditional mode still works
target/release/vudo glab repo list
# Should also work

# 7. Test --dry-run
target/release/vudo --secure --dry-run glab repo list
# Should show what would happen
```

**If validation fails:**
- Check `find_libvudo_env()` searches correct paths
- Verify env vars (VUDO_SOCKET, VUDO_INTERCEPT_VARS) are set
- Add `--verbose` to see debug output
- Check socket permissions: `ls -l /tmp/vudo-*.sock`

---

### Phase 5: Testing & Documentation (Days 8-9)

**Integration tests:**

```rust
// vudo-cli/tests/secure_mode.rs

#[test]
fn test_secret_not_in_proc_environ() {
    // Start vudo in secure mode
    let mut child = Command::new("target/release/vudo")
        .args(&["--secure", "sleep", "5"])
        .spawn()
        .unwrap();
    
    // Give it time to start
    std::thread::sleep(std::time::Duration::from_secs(1));
    
    // Read child's environment
    let environ_path = format!("/proc/{}/environ", child.id());
    let environ = std::fs::read_to_string(&environ_path).unwrap();
    
    // Verify secret is NOT present
    assert!(!environ.contains("GITLAB_TOKEN"));
    assert!(!environ.contains("glpat-"));
    
    child.kill().unwrap();
}

#[test]
fn test_glab_works_with_secure_mode() {
    let output = Command::new("target/release/vudo")
        .args(&["--secure", "glab", "repo", "list"])
        .output()
        .unwrap();
    
    assert!(output.status.success());
}
```

**Deliverables:**
- [ ] Integration test: verify secrets not in `/proc`
- [ ] Integration test: verify glab/jira work
- [ ] Unit tests for socket server
- [ ] Unit tests for interceptor
- [ ] Update README.md
- [ ] Create SECURE-MODE.md guide
- [ ] Performance benchmarks

**✅ Phase 5 Validation:**

Run the full test suite:

```bash
# 1. Run unit tests
cargo test

# 2. Run integration tests
cargo test --test '*' -- --nocapture

# 3. Manual security validation
./scripts/validate_security.sh
# Creates a test tool, runs it, verifies secret not in /proc

# 4. Performance benchmark
hyperfine --warmup 3 \
  'vudo glab repo list' \
  'vudo --secure glab repo list'
# Should show minimal difference (~1-3ms)

# 5. Compatibility test with multiple tools
for tool in glab jira gh; do
  echo "Testing $tool..."
  vudo --secure $tool --version || echo "$tool not installed"
done

# 6. Documentation review
# - [ ] README.md updated with --secure flag
# - [ ] SECURE-MODE.md created
# - [ ] CLAUDE.md updated
# - [ ] Examples in example-config.toml
```

**Final checklist before merging:**
- [ ] All tests pass: `cargo test`
- [ ] Clippy passes: `cargo clippy -- -D warnings`
- [ ] Formatting correct: `cargo fmt --check`
- [ ] Traditional mode still works
- [ ] Secure mode works end-to-end
- [ ] Documentation complete
- [ ] Performance acceptable

---

## Configuration Examples

### Example 1: Enable Secure Mode Globally

```toml
# ~/.config/vudo/config.toml
[global]
vault_user = "phillip.givens"
default_env = "prod"
secure_mode = true              # Enable LD_PRELOAD protection by default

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

**Usage:**
```bash
# Uses secure mode (from config)
vudo glab repo list

# Override: use traditional mode
vudo --no-secure glab repo list
```

### Example 2: Use Secure Mode Per-Command

```toml
# ~/.config/vudo/config.toml
[global]
vault_user = "phillip.givens"
secure_mode = false             # Traditional mode by default
```

**Usage:**
```bash
# Traditional mode
vudo glab repo list

# Secure mode for this command
vudo --secure glab repo list
```

## Rust Advantages for This Feature

### 1. Shared Code Between Components

```rust
// Both CLI and interceptor can share types
// vudo-common/src/protocol.rs (if we create a shared crate)

pub struct SecretRequest {
    pub variable_name: String,
}

pub struct SecretResponse {
    pub value: String,
}
```

### 2. Type Safety Across Process Boundary

```rust
// Compiler ensures both sides handle errors consistently
pub enum SecretError {
    NotFound,
    SocketError(std::io::Error),
    InvalidResponse,
}
```

### 3. Single Build System

```bash
# Build everything with one command
cargo build --release

# Outputs:
# - target/release/vudo (CLI binary)
# - target/release/libvudo_env.so (LD_PRELOAD library)
```

### 4. Memory Safety

- No manual malloc/free in interceptor
- No buffer overflows
- No use-after-free bugs
- Compiler enforces thread safety

### 5. Better Testing

```rust
// Can test CLI and interceptor together
#[cfg(test)]
mod integration_tests {
    use vudo_cli::secure::SecretServer;
    // Import interceptor functions for testing
}
```

## Security Considerations

### Protection Provided

**✅ Protects Against:**
1. **Casual inspection** of process environment (`ps`, `/proc/*/environ`)
2. **Core dumps** exposing environment variables
3. **Subprocess inheritance** of sensitive environment variables
4. **Process listing tools** scanning for secrets
5. **Accidental logging** of environment variables

**⚠️ Partial Protection Against:**
6. **Root memory inspection** - Secrets still briefly in process memory after `getenv()` returns
7. **Debugger attachment** - `gdb`/`strace` can intercept `getenv()` return values

**❌ Does NOT Protect Against:**
8. **Kernel-level memory scanning** by root with kernel modules
9. **Hardware memory readers** with physical access
10. **Compromised libraries** that bypass `getenv()` and read Vault directly

### Security Features

**Socket permissions:**
- Created with 0600 (owner-only)
- Only child process can connect (same UID)
- Cleaned up when vudo exits

**No persistence:**
- Socket exists only while vudo runs
- Secrets cleared when parent exits
- No cache survives process lifetime

**Audit trail:**
- vudo can log which secrets were requested
- Vault already logs all secret fetches

## Performance Considerations

### Overhead Analysis

**Traditional vudo:**
```
Vault fetch: ~100-500ms
Process spawn: ~10-50ms
Total overhead: ~110-550ms (one-time per command)
```

**Secure vudo (first getenv call):**
```
Vault fetch: ~100-500ms
Process spawn: ~10-50ms
First getenv():
  - Socket connect: ~0.5-2ms
  - Request/response: ~0.5-1ms
Total overhead: ~111-553ms (negligible increase)
```

**Secure vudo (cached getenv):**
```
Subsequent getenv() calls: ~0.01ms (memory lookup)
```

**Conclusion:** Secure mode adds ~1-3ms overhead per command - essentially free.

## Migration Guide

### For Existing vudo-rs Users

**Step 1: Update vudo-rs**
```bash
cd ~/repos/vudo-rs
git pull
cargo build --release
```

**Step 2: Install interceptor library**
```bash
sudo cp target/release/libvudo_env.so /usr/local/lib/
sudo chmod 644 /usr/local/lib/libvudo_env.so
```

**Step 3: Enable secure mode (optional)**
```toml
# ~/.config/vudo/config.toml
[global]
secure_mode = true
```

**Step 4: Test it**
```bash
# Run a command
vudo --secure glab repo list

# Verify secret is NOT in environment
ps eww $(pgrep glab) | grep -i token
# Should show nothing
```

### Rollback Strategy

**If secure mode causes issues:**

1. **Disable in config:**
   ```toml
   [global]
   secure_mode = false
   ```

2. **Or use `--no-secure` flag:**
   ```bash
   vudo --no-secure glab repo list
   ```

3. **Traditional vudo still works exactly as before**

## Implementation Timeline

| Phase | Task | Duration | Dependencies |
|-------|------|----------|--------------|
| 1 | Cargo workspace setup | 0.5 days | None |
| 2 | Socket server in parent | 1.5 days | Phase 1 |
| 3 | LD_PRELOAD interceptor | 3 days | Phase 1 |
| 4 | CLI integration | 1 day | Phases 2, 3 |
| 5 | Testing & docs | 2 days | All phases |
| **Total** | **Full implementation** | **8 days** | |

**Rust advantages reduce complexity:**
- Shared types between components
- Single build system
- Better testing infrastructure
- Memory safety by default

## Open Questions

**Q1: Should secure mode be default?**
- **Pro:** Better security posture
- **Con:** Requires libvudo_env.so to be installed
- **Recommendation:** Default to `false`, easy to enable

**Q2: Install location for libvudo_env.so?**
- **Options:** `/usr/local/lib/`, `/usr/lib/`, `~/.local/lib/`
- **Recommendation:** `/usr/local/lib/` (standard for user-installed libraries)

**Q3: Static binaries?**
- **Issue:** LD_PRELOAD doesn't work with statically-linked executables
- **Solution:** Fall back to traditional mode, emit warning
- **Detection:** Can check ELF headers before execution

**Q4: macOS support?**
- **Linux:** LD_PRELOAD (this proposal)
- **macOS:** DYLD_INSERT_LIBRARIES (similar, requires code signing)
- **Recommendation:** Linux-only for MVP, document limitation

## Conclusion

LD_PRELOAD-based secret protection provides significant security improvements for vudo-rs with minimal complexity:

**Security Wins:**
- ✅ Secrets invisible in process listings
- ✅ Defense-in-depth against memory inspection
- ✅ Zero changes to third-party tools
- ✅ No daemon complexity

**Rust Benefits:**
- ✅ Shared code between CLI and interceptor
- ✅ Single build system (Cargo workspace)
- ✅ Type safety across components
- ✅ Memory safety by default
- ✅ Better testing infrastructure

**Implementation:**
- ~8 days for full implementation
- Low risk (traditional mode unaffected)
- Opt-in by default
- Simple parent-child architecture (no daemon!)

**Recommendation:** Approve for implementation

---

**Document Status:** Proposal  
**Author:** Phillip Givens  
**Date:** 2026-06-17  
**Version:** 2.0 (Rust, simplified architecture)

---

## Quick Reference

### Implementation Checklist

**Phase 1: Workspace (0.5 days)**
- [ ] Create workspace Cargo.toml
- [ ] Move code to vudo-cli/
- [ ] Create vudo-intercept/ skeleton
- [ ] ✅ Validation: Both packages build

**Phase 2: Socket Server (1.5 days)**
- [ ] Create secure.rs with SecretServer
- [ ] Modify wrapper.rs with execute_tool_secure()
- [ ] Add threading for socket listener
- [ ] ✅ Validation: Test socket with client

**Phase 3: Interceptor (3 days)**
- [ ] Create getenv_hook.rs
- [ ] Create socket_client.rs
- [ ] Configure as cdylib
- [ ] ✅ Validation: Test with C program + LD_PRELOAD

**Phase 4: Integration (1 day)**
- [ ] Add --secure flag to CLI
- [ ] Add secure_mode to config
- [ ] Wire up execute_tool_secure()
- [ ] ✅ Validation: End-to-end with real tool

**Phase 5: Testing (2 days)**
- [ ] Integration tests
- [ ] Documentation
- [ ] Performance benchmarks
- [ ] ✅ Validation: Full test suite passes

### Key Files to Create/Modify

**New files:**
```
vudo-cli/src/secure.rs           # Socket server
vudo-intercept/Cargo.toml         # Interceptor package
vudo-intercept/src/lib.rs         # Entry point
vudo-intercept/src/getenv_hook.rs # getenv() override
vudo-intercept/src/socket_client.rs # Unix socket client
```

**Modified files:**
```
Cargo.toml                        # Convert to workspace
vudo-cli/src/wrapper.rs           # Add execute_tool_secure()
vudo-cli/src/cli.rs               # Add --secure flag
vudo-cli/src/config.rs            # Add secure_mode option
README.md                         # Document new feature
```

### Common Commands During Development

```bash
# Build everything
cargo build --release

# Test socket server only
cargo test -p vudo-cli secure

# Test interceptor only
cargo test -p vudo-intercept

# Install library
sudo cp target/release/libvudo_env.so /usr/local/lib/

# Debug run
cargo run --bin vudo -- --secure --verbose glab repo list

# Check interceptor is loaded
LD_DEBUG=libs cargo run --bin vudo -- --secure env 2>&1 | grep vudo_env

# Verify symbol export
nm -D target/release/libvudo_env.so | grep getenv

# Test without vudo (direct LD_PRELOAD)
LD_PRELOAD=./target/release/libvudo_env.so \
  VUDO_SOCKET=/tmp/test.sock \
  VUDO_INTERCEPT_VARS=TEST_VAR \
  env
```

### Troubleshooting Quick Guide

| Issue | Check | Fix |
|-------|-------|-----|
| Library not found | `ls /usr/local/lib/libvudo_env.so` | `sudo cp target/release/libvudo_env.so /usr/local/lib/` |
| getenv not intercepted | `nm -D libvudo_env.so \| grep getenv` | Verify `#[no_mangle]` and `cdylib` |
| Socket connection fails | `ls -l /tmp/vudo-*.sock` | Check socket permissions (0600) |
| Parent doesn't respond | Add debug prints in secure.rs | Verify thread spawns correctly |
| Secrets still in /proc | `cat /proc/<pid>/environ` | Check VUDO_INTERCEPT_VARS is set |

### Test Verification Commands

```bash
# Secret NOT in /proc
ps eww $(pgrep glab) | grep -i token  # Should return nothing

# LD_PRELOAD is set
cat /proc/$(pgrep glab)/environ | tr '\0' '\n' | grep LD_PRELOAD
# Should show: LD_PRELOAD=/usr/local/lib/libvudo_env.so

# Socket exists
ls -l /tmp/vudo-*.sock
# Should show: srwx------ (socket, owner-only)

# Library is loaded
lsof -p $(pgrep glab) | grep vudo_env
# Should show libvudo_env.so in memory maps
```
