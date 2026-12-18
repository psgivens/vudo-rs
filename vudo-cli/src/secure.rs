//! Secure mode implementation using Unix domain sockets
//!
//! This module implements a socket-based secret serving architecture where the parent
//! vudo process creates a Unix socket and serves secrets to child processes on-demand.
//!
//! # Architecture
//!
//! 1. Parent creates Unix socket at `/tmp/vudo-{pid}.sock`
//! 2. Parent spawns thread to listen for secret requests
//! 3. Child process connects via LD_PRELOAD interceptor
//! 4. Parent serves secrets, socket auto-cleans on drop

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::{Arc, Mutex};
use std::thread;

/// Secret server that listens on a Unix domain socket and serves secrets to child processes
pub struct SecretServer {
    socket_path: String,
    secrets: Arc<Mutex<HashMap<String, String>>>,
    listener: Option<UnixListener>,
}

impl SecretServer {
    /// Create a new secret server
    ///
    /// # Arguments
    ///
    /// * `pid` - Process ID to use in socket path
    /// * `secrets` - HashMap of environment variable names to secret values
    ///
    /// # Returns
    ///
    /// A new SecretServer instance, or an error if socket creation fails
    pub fn new(pid: u32, secrets: HashMap<String, String>) -> Result<Self, std::io::Error> {
        let socket_path = format!("/tmp/vudo-{}.sock", pid);

        // Remove old socket if it exists
        let _ = std::fs::remove_file(&socket_path);

        // Create Unix socket
        let listener = UnixListener::bind(&socket_path)?;

        // Set socket permissions to owner-only (0600)
        let metadata = std::fs::metadata(&socket_path)?;
        let mut perms = metadata.permissions();
        perms.set_mode(0o600);
        std::fs::set_permissions(&socket_path, perms)?;

        Ok(SecretServer {
            socket_path,
            secrets: Arc::new(Mutex::new(secrets)),
            listener: Some(listener),
        })
    }

    /// Get the socket path
    pub fn socket_path(&self) -> &str {
        &self.socket_path
    }

    /// Start serving secrets in a background thread
    ///
    /// This spawns a thread that listens for connections on the Unix socket.
    /// For each connection, it reads the variable name and responds with the secret value.
    pub fn serve(&mut self) -> Result<(), std::io::Error> {
        let listener = self
            .listener
            .take()
            .expect("Listener already taken - serve() called twice?");
        let secrets = Arc::clone(&self.secrets);

        thread::spawn(move || {
            for stream in listener.incoming() {
                match stream {
                    Ok(stream) => {
                        if let Err(e) = Self::handle_connection(stream, &secrets) {
                            eprintln!("[vudo] Error handling connection: {}", e);
                        }
                    }
                    Err(e) => {
                        eprintln!("[vudo] Error accepting connection: {}", e);
                        break;
                    }
                }
            }
        });

        Ok(())
    }

    /// Handle a single client connection
    fn handle_connection(
        mut stream: UnixStream,
        secrets: &Arc<Mutex<HashMap<String, String>>>,
    ) -> Result<(), std::io::Error> {
        let mut line = String::new();

        // Read variable name (terminated by newline)
        {
            let mut reader = BufReader::new(&stream);
            reader.read_line(&mut line)?;
        }

        let var_name = line.trim().to_string();

        // Look up secret
        let secrets = secrets.lock().unwrap();
        let value = secrets.get(&var_name).map(|s| s.as_str()).unwrap_or("");

        // Send response (no newline - just the raw value)
        stream.write_all(value.as_bytes())?;
        stream.flush()?;

        // Explicitly shutdown the write side to signal EOF to the client
        stream.shutdown(std::net::Shutdown::Write)?;

        Ok(())
    }
}

impl Drop for SecretServer {
    /// Clean up socket file when server is dropped
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.socket_path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::os::unix::net::UnixStream;

    #[test]
    fn test_socket_creation() {
        let mut secrets = HashMap::new();
        secrets.insert("TEST_VAR".to_string(), "test-value".to_string());

        let server = SecretServer::new(99999, secrets);
        assert!(server.is_ok());

        let server = server.unwrap();
        assert!(server.socket_path().contains("vudo-99999.sock"));

        // Socket should exist
        assert!(std::path::Path::new(server.socket_path()).exists());

        // Check permissions
        let metadata = std::fs::metadata(server.socket_path()).unwrap();
        let perms = metadata.permissions();
        assert_eq!(perms.mode() & 0o777, 0o600);
    }

    #[test]
    fn test_socket_cleanup() {
        let secrets = HashMap::new();
        let server = SecretServer::new(99998, secrets).unwrap();
        let socket_path = server.socket_path().to_string();

        assert!(std::path::Path::new(&socket_path).exists());

        drop(server);

        // Socket should be cleaned up
        assert!(!std::path::Path::new(&socket_path).exists());
    }

    #[test]
    fn test_secret_serving() {
        let mut secrets = HashMap::new();
        secrets.insert("TEST_TOKEN".to_string(), "secret-value-123".to_string());

        let mut server = SecretServer::new(99997, secrets).unwrap();
        let socket_path = server.socket_path().to_string();

        server.serve().unwrap();

        // Give thread time to start
        std::thread::sleep(std::time::Duration::from_millis(100));

        // Connect and request secret
        let mut stream = UnixStream::connect(&socket_path).unwrap();
        stream.write_all(b"TEST_TOKEN\n").unwrap();

        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();

        assert_eq!(response, "secret-value-123");
    }

    #[test]
    fn test_nonexistent_secret() {
        let secrets = HashMap::new();
        let mut server = SecretServer::new(99996, secrets).unwrap();
        let socket_path = server.socket_path().to_string();

        server.serve().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));

        let mut stream = UnixStream::connect(&socket_path).unwrap();
        stream.write_all(b"NONEXISTENT\n").unwrap();

        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();

        // Should return empty string for nonexistent secrets
        assert_eq!(response, "");
    }
}
