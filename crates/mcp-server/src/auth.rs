use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

pub const TOKEN_FILE: &str = "session.token";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilityToken(String);

impl CapabilityToken {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn expose_for_cli(&self) -> &str {
        &self.0
    }
}

pub fn init_token(state_dir: &Path) -> io::Result<CapabilityToken> {
    let token = generate_token()?;
    let token_path = state_dir.join(TOKEN_FILE);
    let mut file = private_file_options()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&token_path)?;
    file.write_all(token.as_bytes())?;
    set_private_file(&token_path)?;
    Ok(CapabilityToken::new(token))
}

pub fn validate_token(state_dir: &Path, provided: Option<&str>) -> io::Result<()> {
    let Some(provided) = provided else {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "missing sidecar capability token",
        ));
    };

    let token_path = state_dir.join(TOKEN_FILE);
    ensure_private_file(&token_path)?;
    let expected = fs::read_to_string(token_path)?;
    if expected.trim() != provided.trim() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "invalid sidecar capability token",
        ));
    }

    Ok(())
}

fn generate_token() -> io::Result<String> {
    let mut bytes = [0_u8; 32];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    Ok(format!("{}-{}", hex(&bytes), now))
}

fn hex(bytes: &[u8]) -> String {
    const CHARS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(CHARS[(byte >> 4) as usize] as char);
        out.push(CHARS[(byte & 0x0f) as usize] as char);
    }
    out
}

fn private_file_options() -> OpenOptions {
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    options.mode(0o600);
    options
}

fn set_private_file(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

pub fn ensure_private_file(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.file_type().is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} is not a regular file", path.display()),
        ));
    }

    #[cfg(unix)]
    {
        let mode = metadata.permissions().mode() & 0o777;
        if mode & 0o077 != 0 {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("{} is not private: {mode:o}", path.display()),
            ));
        }
    }

    Ok(())
}
