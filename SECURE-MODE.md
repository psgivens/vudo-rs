# Secure Mode Guide

**vudo-rs LD_PRELOAD Secret Protection**

## Overview

Secure mode (enabled by default) prevents secrets from appearing in `/proc/<pid>/environ` by using LD_PRELOAD interception. Instead of passing secrets as environment variables, vudo serves them on-demand via Unix domain socket.

**Note:** Secure mode only works with C/C++ binaries that call `getenv()`. Go, Python, Node.js, and Ruby programs are automatically detected and fall back to traditional environment variable mode.

## How It Works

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

## Installation

### 1. Build vudo

```bash
cd ~/repos/vudo-rs
cargo build --release
```

### 2. Install the Interceptor Library

```bash
# Copy library to system location
sudo cp target/release/libvudo_env.so /usr/local/lib/
sudo chmod 644 /usr/local/lib/libvudo_env.so

# Update library cache (Linux)
sudo ldconfig
```

### 3. Verify Installation

```bash
# Check library is in cache
ldconfig -p | grep libvudo_env

# Should show: libvudo_env.so (libc6,x86-64) => /usr/local/lib/libvudo_env.so
```

## Usage

### Default Behavior (v0.2+)

**Secure mode is enabled by default.** Use `--use-env-vars` to opt into traditional mode:

```bash
# Secure mode (default)
vudo glab repo list

# Traditional mode (opt-in)
vudo --use-env-vars glab repo list
```

### Global Configuration

Disable secure mode by default in `~/.config/vudo/config.toml`:

```toml
[global]
vault_user = "your.username"
default_env = "prod"
secure_mode = false             # Disable secure mode (use traditional env vars)

[tools.glab]
vault_path = "kv/private/{username}/glab/{env}"
vault_field = "token"
env_var = "GITLAB_TOKEN"
```

With `secure_mode = true`, all commands use secure mode unless you specify `--no-secure`.

### Option 3: Dry-Run to Preview

See what would happen without executing:

```bash
vudo --secure --dry-run glab repo list
```

Output:
```
Dry Run Mode (Secure)
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Mode: Secure (LD_PRELOAD interception)
Socket: /tmp/vudo-57473.sock

Would fetch secrets:
  • kv/private/your.username/glab/prod (field: token)
    → GITLAB_TOKEN (via socket)

Would set environment:
  • LD_PRELOAD=/usr/local/lib/libvudo_env.so
  • VUDO_SOCKET=/tmp/vudo-57473.sock
  • VUDO_INTERCEPT_VARS=GITLAB_TOKEN

Would execute:
  glab repo list
```

## Verification

### Verify Secrets Are Protected

Terminal 1:
```bash
# Start a long-running process in secure mode
vudo --secure sleep 60 &
VUDO_PID=$!
```

Terminal 2:
```bash
# Find the child process (sleep)
CHILD_PID=$(pgrep -P $VUDO_PID sleep)

# Check environment - SECRET should NOT appear
cat /proc/$CHILD_PID/environ | tr '\0' '\n' | grep -i token
# Output: (nothing)

# Check LD_PRELOAD IS set
cat /proc/$CHILD_PID/environ | tr '\0' '\n' | grep LD_PRELOAD
# Output: LD_PRELOAD=/usr/local/lib/libvudo_env.so

# Check with ps - secret should NOT appear
ps eww $CHILD_PID | grep -i token
# Output: (nothing)
```

Terminal 1:
```bash
# Clean up
kill $VUDO_PID
```

### Verify Socket Cleanup

```bash
# Start vudo
vudo --secure sleep 30 &
PID=$!

# Socket should exist
ls -l /tmp/vudo-$PID.sock
# Should show: srwx------ (socket, owner-only)

# Kill vudo
kill $PID

# Socket should be cleaned up
ls -l /tmp/vudo-$PID.sock
# Should show: No such file or directory
```

## Security Benefits

### ✅ Protects Against

1. **Casual inspection** of process environment (`ps`, `/proc/*/environ`)
2. **Core dumps** exposing environment variables
3. **Subprocess inheritance** of sensitive environment variables
4. **Process listing tools** scanning for secrets
5. **Accidental logging** of environment variables

### ⚠️ Partial Protection Against

6. **Root memory inspection** - Secrets briefly in process memory after `getenv()` returns
7. **Debugger attachment** - `gdb`/`strace` can intercept `getenv()` return values

### ❌ Does NOT Protect Against

8. **Kernel-level memory scanning** by root with kernel modules
9. **Hardware memory readers** with physical access
10. **Compromised libraries** that bypass `getenv()` and read Vault directly

## Troubleshooting

### "libvudo_env.so not found"

**Problem:** vudo can't find the interceptor library.

**Solution:**
```bash
# Check if library is installed
ls -l /usr/local/lib/libvudo_env.so

# If not, install it:
cargo build --release
sudo cp target/release/libvudo_env.so /usr/local/lib/
sudo chmod 644 /usr/local/lib/libvudo_env.so
sudo ldconfig
```

### "Failed to create secret server"

**Problem:** Socket creation failed (permission issue or path doesn't exist).

**Solution:**
```bash
# Check /tmp is writable
touch /tmp/test && rm /tmp/test

# Check disk space
df -h /tmp

# Try with verbose output
vudo --secure --verbose glab repo list
```

### Secure mode falls back to traditional

**Problem:** You see "Falling back to traditional mode" message.

**Solution:**
```bash
# Run with verbose to see why
vudo --secure --verbose glab repo list

# Common causes:
# 1. Library not installed
# 2. Statically-linked executables (not supported)
# 3. Socket permission issues
```

### Tool hangs or doesn't work

**Problem:** Tool starts but doesn't receive secrets.

**Solution:**
```bash
# Check if tool is dynamically linked
ldd $(which glab)
# Should show: dynamically linked (uses shared libs)

# Static binaries DON'T work with LD_PRELOAD
# If you see "not a dynamic executable", use traditional mode:
vudo --no-secure glab repo list
```

### Secrets still appear in /proc

**Problem:** Despite using secure mode, secrets are in `/proc/<pid>/environ`.

**Solution:**
```bash
# Verify secure mode is actually enabled
vudo --secure --dry-run env | head -5
# Should show: "Dry Run Mode (Secure)"

# Check LD_PRELOAD is set
vudo --secure env | grep LD_PRELOAD
# Should show: LD_PRELOAD=/usr/local/lib/libvudo_env.so

# If not, secure mode isn't working - check library installation
```

## Performance

Secure mode adds minimal overhead:

| Operation | Traditional | Secure | Overhead |
|-----------|------------|--------|----------|
| Vault fetch | 100-500ms | 100-500ms | 0ms |
| Process spawn | 10-50ms | 10-50ms | 0ms |
| First getenv() | ~0ms | ~2ms | ~2ms |
| Cached getenv() | ~0ms | ~0.01ms | ~0.01ms |
| **Total** | **110-550ms** | **112-552ms** | **~2ms** |

The performance impact is negligible for CLI tools.

## Compatibility

### ✅ Compatible

- Dynamically-linked executables (most CLI tools)
- Linux (tested on Ubuntu, Debian, RHEL, WSL2)
- Standard shell tools (bash, zsh, etc.)

### ❌ Incompatible

- Statically-linked executables (no dynamic linking)
- macOS (requires DYLD_INSERT_LIBRARIES, different implementation)
- Windows (no LD_PRELOAD equivalent)
- Go binaries (some, depends on cgo usage)

### Check Compatibility

```bash
# Check if tool is dynamically linked
ldd $(which glab)

# If you see shared libraries listed, it's compatible
# If you see "not a dynamic executable", it's NOT compatible
```

## Advanced Usage

### Debugging

Enable verbose output to see what's happening:

```bash
vudo --secure --verbose glab repo list
```

Output:
```
[DEBUG] Secure mode enabled
[DEBUG] Fetching secrets from Vault...
[DEBUG] Vault path: kv/private/your.username/glab/prod
[DEBUG] Fetched 1 secret(s)
[DEBUG] Secret server listening on /tmp/vudo-12345.sock
[DEBUG] Using interceptor library: /usr/local/lib/libvudo_env.so
[DEBUG] Intercepting variables: GITLAB_TOKEN
[DEBUG] Executing: glab repo list
... (glab output) ...
[DEBUG] Child process exited, cleaning up socket
```

### Testing Without Real Tools

Use the built-in test socket client:

```bash
# Terminal 1: Start vudo with a long sleep
vudo --secure sleep 300 &
VUDO_PID=$!

# Terminal 2: Test socket communication
./test_socket_client /tmp/vudo-$VUDO_PID.sock GITLAB_TOKEN

# Terminal 1: Clean up
kill $VUDO_PID
```

### Environment Variable Inspection

Compare traditional vs secure mode:

```bash
# Traditional mode - secret IS in environment
vudo env | grep -i token
# Output: GITLAB_TOKEN=glpat-xxxxxxxxxxxx

# Secure mode - secret NOT in environment
vudo --secure env | grep -i token
# Output: (nothing)

# But the tool still receives it!
# The interceptor library serves it via socket
```

## Migration Guide

### Enabling Secure Mode Gradually

**Phase 1: Test with single tool**
```bash
# Test with one tool first
vudo --secure glab repo list

# Verify it works
vudo --secure --verbose glab repo list
```

**Phase 2: Enable for critical tools**
```bash
# Use secure mode for tools with high-value secrets
alias vudo-secure='vudo --secure'

vudo-secure glab repo list
vudo-secure jira issue list
```

**Phase 3: Enable globally**
```toml
# ~/.config/vudo/config.toml
[global]
secure_mode = true
```

**Phase 4: Handle incompatible tools**
```bash
# For tools that don't work with secure mode
vudo --no-secure some-static-binary
```

### Rollback

If you encounter issues, disable secure mode:

```bash
# Per-command
vudo --no-secure glab repo list

# Or remove from config
sed -i '/secure_mode/d' ~/.config/vudo/config.toml
```

Traditional mode always works as a fallback.

## FAQ

### Q: Does secure mode work with `vudo shell`?

**A:** Not yet. Secure mode currently only works with single tool invocations. Shell mode support is planned for a future release.

### Q: Can root still see my secrets?

**A:** Yes. Root can always inspect process memory. Secure mode makes casual inspection harder, but it's not protection against root-level attackers.

### Q: Does this work on macOS?

**A:** Not yet. macOS requires `DYLD_INSERT_LIBRARIES` instead of `LD_PRELOAD`, and has additional security restrictions (SIP). Linux-only for now.

### Q: What if my tool is written in Go?

**A:** It depends. Pure Go binaries are often statically linked (incompatible). Go binaries using cgo are usually dynamically linked (compatible). Test with `ldd $(which tool)`.

### Q: Can I use both modes at the same time?

**A:** No, but you can use different modes for different tools:
```bash
vudo --secure glab repo list      # Secure
vudo --no-secure other-tool args  # Traditional
```

### Q: Does this prevent memory dumps?

**A:** Partially. Secrets don't appear in environment variables (which are dumped), but they briefly exist in heap memory after `getenv()` returns. A comprehensive memory dump could still capture them.

### Q: Is there any downside to using secure mode?

**A:** Very minimal:
- Requires library installation (~500KB)
- Adds ~2ms to first secret access
- Only works with dynamically-linked executables
- Slightly more complex troubleshooting

For most use cases, the security benefits outweigh the minor overhead.

## Related Documentation

- [LD_PRELOAD-PROPOSAL.md](./LD_PRELOAD-PROPOSAL.md) - Detailed architecture
- [IMPLEMENTATION_PLAN.md](./IMPLEMENTATION_PLAN.md) - Implementation details
- [README.md](./README.md) - General vudo documentation
- [CLAUDE.md](./CLAUDE.md) - Codebase documentation

## Support

If you encounter issues:

1. Check this guide's Troubleshooting section
2. Run with `--verbose` to see detailed output
3. Verify library installation: `ldconfig -p | grep libvudo_env`
4. Check compatibility: `ldd $(which your-tool)`
5. Fall back to traditional mode: `vudo --no-secure`

---

**Last Updated:** 2026-06-17  
**Version:** vudo-rs 0.2.0

## Python Limitation (IMPORTANT)

**Secure mode does NOT work with Python-based tools.**

### Why?

Python reads environment variables at interpreter startup and caches them in `os.environ`. The Python interpreter does NOT call `getenv()` when you access `os.environ` - it reads from a cached dictionary populated during initialization.

This means:
- Our LD_PRELOAD hook of `getenv()` is never called
- Secrets must be in the environment for Python to see them
- If secrets are in the environment, they're visible in `/proc/<pid>/environ`
- **Secure mode provides no benefit for Python tools**

### Auto-Detection

vudo automatically detects Python tools and falls back to traditional mode:

```bash
$ vudo --secure jira list
⚠️  Python tool detected: jira
   Secure mode doesn't work with Python (environment cached at startup)
   Falling back to traditional mode
```

Detection works by:
1. Checking if the tool is `python` or `python3`
2. Reading the tool's shebang line (`#!/usr/bin/env python3`)
3. Checking if the resolved path contains `python` (e.g., pipx virtual environments)

### Workaround for Python

**Use traditional mode** (the default):

```bash
# Traditional mode works perfectly with Python
vudo jira list --prefix TSSE
```

Traditional mode passes secrets via environment variables, which Python can read normally.

### Other Interpreted Languages

The same limitation applies to:
- Ruby (caches ENV at startup)
- Node.js (caches process.env at startup)
- Perl (caches %ENV at startup)
- Any language that caches environment variables

**Recommendation:** Use traditional mode (default) for all interpreted language tools.

