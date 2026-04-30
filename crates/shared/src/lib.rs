//! Shared types for the Zellij pane-watching plugin and MCP sidecar.
//!
//! Protocol, pane identity, and bounded buffer contracts live here so the plugin
//! and sidecar cannot drift into separate state models.

pub mod buffer;
pub mod jsonl_store;
pub mod pane_identity;
pub mod protocol;

pub use buffer::{BufferBounds, BufferError, BufferRead, BufferStats, CapturedLine, OutputBuffer};
pub use jsonl_store::{append_bounded_jsonl, append_jsonl_records, compact_jsonl_records};
pub use pane_identity::{ObservedPane, PaneIdentity, PaneKind};
pub use protocol::{
    CaptureEvent, CaptureRecord, Cursor, PluginPermissionState, PluginStatus, ReadError,
    WatchRequest, WatchRequestState, WatchRequestStatus, WatchState, WatchedPane, CAPTURES_FILE,
    PLUGIN_STATUS_FILE, WATCH_REQUEST_FILE, WATCH_REQUEST_STATUS_FILE,
};

/// Current on-disk/IPC format version for scaffolded state.
pub const STATE_FORMAT_VERSION: u32 = 1;
