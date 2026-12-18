//! Unix socket client for connecting to parent vudo process
//!
//! This module handles communication with the parent vudo process via Unix domain socket.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;

/// Fetch a secret from the parent vudo process via Unix socket
///
/// # Arguments
///
/// * `socket_path` - Path to the Unix domain socket (e.g., /tmp/vudo-1234.sock)
/// * `var_name` - Name of the environment variable to fetch
///
/// # Returns
///
/// The secret value as a String, or an error if the connection fails
pub fn fetch_secret(socket_path: &str, var_name: &str) -> Result<String, std::io::Error> {
    // Connect to parent vudo process
    let mut stream = UnixStream::connect(socket_path)?;

    // Send variable name with newline
    stream.write_all(var_name.as_bytes())?;
    stream.write_all(b"\n")?;
    stream.flush()?;

    // Read response (entire value until EOF)
    let mut buffer = Vec::new();
    stream.read_to_end(&mut buffer)?;

    // Convert to string
    String::from_utf8(buffer)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fetch_secret_error_on_nonexistent_socket() {
        let result = fetch_secret("/nonexistent/socket.sock", "TEST_VAR");
        assert!(result.is_err());
    }
}
