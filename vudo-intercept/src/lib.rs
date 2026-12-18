//! LD_PRELOAD interceptor library for vudo
//!
//! This library intercepts getenv() calls to serve secrets from the parent vudo process
//! via Unix domain socket, preventing secrets from appearing in /proc/<pid>/environ.
//!
//! # Architecture
//!
//! - Parent vudo process creates Unix socket and serves secrets
//! - Child process loaded with LD_PRELOAD=libvudo_env.so
//! - getenv() calls for configured variables are intercepted
//! - Interceptor fetches secrets from parent via socket
//! - Non-secret variables pass through to real getenv()
//!
//! # Usage
//!
//! This library is loaded automatically by vudo when using --secure mode.
//! Environment variables required:
//! - `VUDO_SOCKET` - Path to Unix domain socket
//! - `VUDO_INTERCEPT_VARS` - Comma-separated list of variables to intercept
//!
//! # Example
//!
//! ```bash
//! LD_PRELOAD=/usr/local/lib/libvudo_env.so \
//!   VUDO_SOCKET=/tmp/vudo-1234.sock \
//!   VUDO_INTERCEPT_VARS=SECRET_TOKEN,API_KEY \
//!   my-app
//! ```

mod getenv_hook;
mod socket_client;

// Re-export the hooked getenv function
pub use getenv_hook::getenv;
