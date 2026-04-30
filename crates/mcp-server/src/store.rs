use std::collections::VecDeque;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use zellij_mcp_shared::{PluginStatus, WatchRequest, WatchRequestState, WatchRequestStatus};

use crate::auth::{self, CapabilityToken};

pub use zellij_mcp_shared::{
    CaptureRecord, CAPTURES_FILE, PLUGIN_STATUS_FILE, WATCH_REQUEST_FILE, WATCH_REQUEST_STATUS_FILE,
};

#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

pub const DEFAULT_MAX_STALENESS: Duration = Duration::from_secs(10);
pub const DEFAULT_MAX_FUTURE_SKEW: Duration = Duration::from_secs(2);
pub const DEFAULT_REQUEST_TTL: Duration = Duration::from_secs(300);

#[derive(Debug, Clone)]
pub struct StoreReader {
    state_dir: PathBuf,
    max_staleness: Duration,
    max_future_skew: Duration,
    request_ttl: Duration,
}

impl StoreReader {
    pub fn new(state_dir: impl Into<PathBuf>) -> Self {
        Self {
            state_dir: state_dir.into(),
            max_staleness: DEFAULT_MAX_STALENESS,
            max_future_skew: DEFAULT_MAX_FUTURE_SKEW,
            request_ttl: DEFAULT_REQUEST_TTL,
        }
    }

    pub fn init_state(&self) -> io::Result<CapabilityToken> {
        fs::create_dir_all(&self.state_dir)?;
        set_private_dir(&self.state_dir)?;

        let captures = self.captures_path();
        let _file = private_file_options()
            .create(true)
            .append(true)
            .open(&captures)?;
        set_private_file(&captures)?;
        let plugin_status = self.plugin_status_path();
        let _file = private_file_options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&plugin_status)?;
        set_private_file(&plugin_status)?;

        auth::init_token(&self.state_dir)
    }

    pub fn read_recent(&self, token: Option<&str>, limit: usize) -> io::Result<Vec<CaptureRecord>> {
        auth::validate_token(&self.state_dir, token)?;
        ensure_private_dir(&self.state_dir)?;
        let captures = self.captures_path();
        auth::ensure_private_file(&captures)?;

        let file = File::open(captures)?;
        let mut records = VecDeque::with_capacity(limit.max(1));
        for line in BufReader::new(file).lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            let record: CaptureRecord = serde_json::from_str(&line).map_err(|error| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("invalid capture record: {error}"),
                )
            })?;
            if records.len() == limit {
                records.pop_front();
            }
            records.push_back(record);
        }

        self.ensure_latest_record_fresh(records.back())?;
        Ok(records.into_iter().collect())
    }

    pub fn read_plugin_status(&self, token: Option<&str>) -> io::Result<PluginStatus> {
        self.read_plugin_status_with_staleness(token, true)
    }

    pub fn read_plugin_status_allow_stale(&self, token: Option<&str>) -> io::Result<PluginStatus> {
        self.read_plugin_status_with_staleness(token, false)
    }

    fn read_plugin_status_with_staleness(
        &self,
        token: Option<&str>,
        enforce_staleness: bool,
    ) -> io::Result<PluginStatus> {
        auth::validate_token(&self.state_dir, token)?;
        ensure_private_dir(&self.state_dir)?;
        let path = self.plugin_status_path();
        auth::ensure_private_file(&path)?;
        let data = fs::read_to_string(path)?;
        if data.trim().is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "plugin has not published status yet",
            ));
        }
        let status: PluginStatus = serde_json::from_str(&data).map_err(|error| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("invalid plugin status: {error}"),
            )
        })?;
        self.ensure_plugin_status_valid(&status, enforce_staleness)?;
        Ok(status)
    }

    pub fn write_watch_request(
        &self,
        token: Option<&str>,
        tab_id: Option<u32>,
        pane_id: Option<u32>,
        label: String,
        requester: Option<String>,
    ) -> io::Result<WatchRequest> {
        auth::validate_token(&self.state_dir, token)?;
        ensure_private_dir(&self.state_dir)?;
        if let Ok(status) = self.read_watch_request_status(token) {
            if status.state == WatchRequestState::Pending {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!("watch request already pending: {}", status.request_id),
                ));
            }
        }

        let requested_at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::ZERO)
            .as_millis() as u64;
        let requester = requester.unwrap_or_else(|| "local MCP client".to_owned());
        let request = WatchRequest {
            request_id: format!(
                "watch-{}-{}-{requested_at_ms}",
                tab_id
                    .map(|id| id.to_string())
                    .unwrap_or_else(|| "choose".to_owned()),
                pane_id
                    .map(|id| id.to_string())
                    .unwrap_or_else(|| "pane".to_owned())
            ),
            tab_id,
            pane_id,
            requester,
            label,
            requested_at_ms,
        };
        let status = WatchRequestStatus {
            request_id: request.request_id.clone(),
            tab_id,
            pane_id,
            requester: request.requester.clone(),
            label: request.label.clone(),
            requested_at_ms,
            updated_at_ms: requested_at_ms,
            state: WatchRequestState::Pending,
            message: "waiting for user approval in Zellij".to_owned(),
        };
        let path = self.state_dir.join(WATCH_REQUEST_FILE);
        let data = serde_json::to_vec(&request).map_err(|error| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("invalid request: {error}"),
            )
        })?;
        fs::write(&path, data)?;
        set_private_file(&path)?;
        self.write_watch_request_status(&status)?;
        Ok(request)
    }

    pub fn read_watch_request_status(&self, token: Option<&str>) -> io::Result<WatchRequestStatus> {
        auth::validate_token(&self.state_dir, token)?;
        ensure_private_dir(&self.state_dir)?;

        let path = self.state_dir.join(WATCH_REQUEST_STATUS_FILE);
        auth::ensure_private_file(&path)?;
        let data = fs::read_to_string(path)?;
        let mut status: WatchRequestStatus = serde_json::from_str(&data).map_err(|error| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("invalid request status: {error}"),
            )
        })?;

        if status.state == WatchRequestState::Pending && self.request_is_expired(&status) {
            status.state = WatchRequestState::Expired;
            status.message = "watch request expired before user approval".to_owned();
        }

        Ok(status)
    }

    fn write_watch_request_status(&self, status: &WatchRequestStatus) -> io::Result<()> {
        let path = self.state_dir.join(WATCH_REQUEST_STATUS_FILE);
        let data = serde_json::to_vec(status).map_err(|error| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("invalid request status: {error}"),
            )
        })?;
        fs::write(&path, data)?;
        set_private_file(&path)
    }

    fn request_is_expired(&self, status: &WatchRequestStatus) -> bool {
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::ZERO)
            .as_millis() as u64;
        now_ms.saturating_sub(status.requested_at_ms) > self.request_ttl.as_millis() as u64
    }

    fn captures_path(&self) -> PathBuf {
        self.state_dir.join(CAPTURES_FILE)
    }

    fn plugin_status_path(&self) -> PathBuf {
        self.state_dir.join(PLUGIN_STATUS_FILE)
    }

    fn ensure_plugin_status_valid(
        &self,
        status: &PluginStatus,
        enforce_staleness: bool,
    ) -> io::Result<()> {
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::ZERO)
            .as_millis() as u64;

        let max_future_skew_ms = self.max_future_skew.as_millis() as u64;
        if status.updated_at_ms > now_ms.saturating_add(max_future_skew_ms) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "plugin status timestamp is too far in the future",
            ));
        }

        let max_staleness_ms = self.max_staleness.as_millis() as u64;
        if enforce_staleness && now_ms.saturating_sub(status.updated_at_ms) > max_staleness_ms {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "plugin status is stale",
            ));
        }

        Ok(())
    }

    fn ensure_latest_record_fresh(&self, latest_record: Option<&CaptureRecord>) -> io::Result<()> {
        let Some(latest_record) = latest_record else {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "capture file has no plugin sync records",
            ));
        };

        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::ZERO)
            .as_secs();

        if latest_record.captured_at > now + self.max_future_skew.as_secs() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "capture record timestamp is too far in the future",
            ));
        }

        Ok(())
    }
}

fn private_file_options() -> OpenOptions {
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    options.mode(0o600);
    options
}

fn set_private_dir(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

fn set_private_file(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

fn ensure_private_dir(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.file_type().is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("state path {} is not a directory", path.display()),
        ));
    }

    #[cfg(unix)]
    {
        let mode = metadata.permissions().mode() & 0o777;
        if mode & 0o077 != 0 {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!(
                    "state directory {} is not private: {mode:o}",
                    path.display()
                ),
            ));
        }
    }

    Ok(())
}
