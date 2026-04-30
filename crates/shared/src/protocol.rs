use serde::{Deserialize, Serialize};

use crate::buffer::BufferRead;
use crate::pane_identity::PaneIdentity;

pub const CAPTURES_FILE: &str = "captures.jsonl";
pub const PLUGIN_STATUS_FILE: &str = "plugin-status.json";
pub const WATCH_REQUEST_FILE: &str = "watch-request.json";
pub const WATCH_REQUEST_STATUS_FILE: &str = "watch-request-status.json";

/// Opaque cursor exposed to MCP clients for delta reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Cursor {
    pub after_seq: u64,
}

impl Cursor {
    pub const fn start() -> Self {
        Self { after_seq: 0 }
    }

    pub const fn after(after_seq: u64) -> Self {
        Self { after_seq }
    }
}

/// User-visible watch lifecycle shared by plugin and sidecar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WatchState {
    Unwatched,
    Watched,
    Revoked,
    Stale,
    Suspended,
}

impl WatchState {
    pub const fn is_readable(self) -> bool {
        matches!(self, Self::Watched)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchedPane {
    pub identity: PaneIdentity,
    pub state: WatchState,
    pub cursor: Cursor,
}

impl WatchedPane {
    pub fn new(identity: PaneIdentity) -> Self {
        Self {
            identity,
            state: WatchState::Watched,
            cursor: Cursor::start(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureEvent {
    pub pane: PaneIdentity,
    pub seq: u64,
    pub captured_at_ms: u64,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchRequest {
    pub request_id: String,
    pub tab_id: Option<u32>,
    pub pane_id: Option<u32>,
    #[serde(default = "default_requester")]
    pub requester: String,
    pub label: String,
    pub requested_at_ms: u64,
}

fn default_requester() -> String {
    "local MCP client".to_owned()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WatchRequestState {
    NoRequest,
    Pending,
    Approved,
    Denied,
    Expired,
    Revoked,
    Stale,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchRequestStatus {
    pub request_id: String,
    pub tab_id: Option<u32>,
    pub pane_id: Option<u32>,
    #[serde(default = "default_requester")]
    pub requester: String,
    pub label: String,
    pub requested_at_ms: u64,
    pub updated_at_ms: u64,
    pub state: WatchRequestState,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PluginPermissionState {
    Pending,
    Granted,
    Denied,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginStatus {
    pub session_id: String,
    pub updated_at_ms: u64,
    pub permission: PluginPermissionState,
    pub pane_count: usize,
    pub watched_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureRecord {
    pub captured_at: u64,
    pub captured_at_ms: u64,
    pub pane: PaneIdentity,
    #[serde(default)]
    pub consent_epoch: u64,
    #[serde(default = "default_watch_state")]
    pub watch_state: WatchState,
    pub read: BufferRead,
}

fn default_watch_state() -> WatchState {
    WatchState::Watched
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReadError {
    Unwatched,
    PermissionRevoked,
    StaleState,
    Suspended,
    PaneIdentityMismatch,
    StaleCursor { oldest_seq: u64, newest_seq: u64 },
}
