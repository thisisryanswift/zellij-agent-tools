//! Shared types for the Zellij pane-watching plugin and MCP sidecar.
//!
//! Protocol, pane identity, and bounded buffer contracts live here so the plugin
//! and sidecar cannot drift into separate state models.

pub mod buffer;
pub mod pane_identity;
pub mod protocol;

pub use buffer::{BufferBounds, BufferError, BufferRead, BufferStats, CapturedLine, OutputBuffer};
pub use pane_identity::{ObservedPane, PaneIdentity, PaneKind};
pub use protocol::{
    CaptureEvent, Cursor, ReadError, WatchRequest, WatchRequestState, WatchRequestStatus,
    WatchState, WatchedPane,
};

/// Current on-disk/IPC format version for scaffolded state.
pub const STATE_FORMAT_VERSION: u32 = 1;
