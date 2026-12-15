use std::net::TcpStream;
use std::path::{Path, PathBuf};

/// Placeholder so shared code type-checks off Unix. Connecting always
/// fails plainly: Windows LocalAPI (named pipe) is not implemented.
pub type CoreStream = TcpStream;

pub fn connect_core(_path: &Path) -> std::io::Result<CoreStream> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "hc-tailscale prototype is Unix-only (Windows named-pipe LocalAPI not implemented)",
    ))
}

pub fn http_get_unix(_socket: &Path, _request_path: &str) -> Result<String, String> {
    Err("whois: Unix LocalAPI socket not available on this platform".into())
}

pub fn socket_candidates(
    socket_override: Option<&Path>,
    _session_override: Option<&str>,
) -> Vec<PathBuf> {
    socket_override
        .map(|p| vec![p.to_path_buf()])
        .unwrap_or_default()
}
