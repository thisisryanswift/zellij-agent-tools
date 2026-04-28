use std::collections::BTreeMap;
use std::io;

use serde::{Deserialize, Serialize};
use zellij_mcp_shared::{
    BufferStats, CapturedLine, Cursor, PaneIdentity, WatchRequestStatus, WatchState,
};

use crate::store::{CaptureRecord, StoreReader};

const STORE_READ_LIMIT: usize = 1024;
const MAX_TOOL_LINES: usize = 200;

#[derive(Debug, Clone)]
pub struct ToolService {
    store: StoreReader,
}

impl ToolService {
    pub fn new(store: StoreReader) -> Self {
        Self { store }
    }

    pub fn get_watch_status(&self, token: Option<&str>) -> ToolResult<WatchStatus> {
        let records = self.read_records(token)?;
        Ok(ToolOutput::new(
            format!(
                "capture state is fresh; {} record(s) available",
                records.len()
            ),
            WatchStatus {
                fresh: true,
                record_count: records.len(),
                watched_count: watched_panes_from_records(&records).len(),
            },
        ))
    }

    pub fn list_watched_panes(&self, token: Option<&str>) -> ToolResult<WatchedPanes> {
        let records = self.read_records(token)?;
        let panes = watched_panes_from_records(&records);
        Ok(ToolOutput::new(
            format!("{} watched pane(s)", panes.len()),
            WatchedPanes { panes },
        ))
    }

    pub fn get_watch_request_status(&self, token: Option<&str>) -> ToolResult<WatchRequestStatus> {
        let status = self
            .store
            .read_watch_request_status(token)
            .map_err(ToolError::from_store_error)?;
        Ok(ToolOutput::new(
            format!("watch request is {:?}", status.state),
            status,
        ))
    }

    pub fn read_pane_snapshot(
        &self,
        token: Option<&str>,
        pane: &PaneIdentity,
        limit: usize,
    ) -> ToolResult<PaneRead> {
        ensure_limit(limit)?;
        let records = self.read_records(token)?;
        let state = pane_state(&records, pane)?;
        ensure_readable(state)?;

        let Some(state_record) = latest_pane_record(&records, pane) else {
            return Err(ToolError::PaneNotSelected);
        };
        let record = latest_output_record(&records, pane).unwrap_or(state_record);
        let lines = take_latest(record.read.lines.clone(), limit);
        Ok(read_output(pane.clone(), record, lines))
    }

    pub fn read_pane_events(
        &self,
        token: Option<&str>,
        pane: &PaneIdentity,
        cursor: Cursor,
        limit: usize,
    ) -> ToolResult<PaneRead> {
        ensure_limit(limit)?;
        let records = self.read_records(token)?;
        let state = pane_state(&records, pane)?;
        ensure_readable(state)?;

        let mut matching_records = records
            .iter()
            .filter(|record| record.pane == *pane)
            .peekable();
        if matching_records.peek().is_none() {
            return Err(ToolError::PaneNotSelected);
        }

        let mut lines = Vec::new();
        let mut latest_record = None;
        for record in matching_records {
            latest_record = Some(record);
            for line in &record.read.lines {
                if line.seq > cursor.after_seq {
                    lines.push(line.clone());
                    if lines.len() == limit {
                        break;
                    }
                }
            }
            if lines.len() == limit {
                break;
            }
        }

        let Some(record) = latest_record else {
            return Err(ToolError::PaneNotSelected);
        };
        Ok(read_output(pane.clone(), record, lines))
    }

    fn read_records(&self, token: Option<&str>) -> Result<Vec<CaptureRecord>, ToolError> {
        self.store
            .read_recent(token, STORE_READ_LIMIT)
            .map_err(ToolError::from_store_error)
    }
}

pub type ToolResult<T> = Result<ToolOutput<T>, ToolError>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolOutput<T> {
    pub content: String,
    pub data: T,
}

impl<T> ToolOutput<T> {
    pub fn new(content: String, data: T) -> Self {
        Self { content, data }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchStatus {
    pub fresh: bool,
    pub record_count: usize,
    pub watched_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchedPanes {
    pub panes: Vec<WatchedPaneSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchedPaneSummary {
    pub pane: PaneIdentity,
    pub watch_state: WatchState,
    pub captured_at_ms: u64,
    pub stats: BufferStats,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneRead {
    pub pane: PaneIdentity,
    pub captured_at_ms: u64,
    pub cursor: Cursor,
    pub stats: BufferStats,
    pub lines: Vec<CapturedLine>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolError {
    Unauthorized,
    CaptureUnavailable,
    CaptureStale,
    PaneNotSelected,
    PaneIdentityMismatch,
    PermissionRevoked,
    BoundsExceeded { max_lines: usize, requested: usize },
    StoreInvalid,
}

impl ToolError {
    fn from_store_error(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::PermissionDenied => Self::Unauthorized,
            io::ErrorKind::UnexpectedEof | io::ErrorKind::NotFound => Self::CaptureUnavailable,
            io::ErrorKind::TimedOut => Self::CaptureStale,
            io::ErrorKind::InvalidData | io::ErrorKind::InvalidInput => Self::StoreInvalid,
            _ => Self::StoreInvalid,
        }
    }
}

fn watched_panes_from_records(records: &[CaptureRecord]) -> Vec<WatchedPaneSummary> {
    let mut latest_by_pane: BTreeMap<String, &CaptureRecord> = BTreeMap::new();
    for record in records {
        latest_by_pane.insert(pane_key(&record.pane), record);
    }

    latest_by_pane
        .into_values()
        .filter(|record| record.watch_state == WatchState::Watched)
        .map(|record| WatchedPaneSummary {
            pane: record.pane.clone(),
            watch_state: record.watch_state,
            captured_at_ms: record.captured_at_ms,
            stats: record.read.stats,
        })
        .collect()
}

fn pane_state(records: &[CaptureRecord], pane: &PaneIdentity) -> Result<WatchState, ToolError> {
    let mut saw_same_raw_id = false;
    let mut latest_state = None;

    for record in records {
        if record.pane.pane_id == pane.pane_id && record.pane.tab_id == pane.tab_id {
            saw_same_raw_id = true;
        }
        if record.pane == *pane {
            latest_state = Some(record.watch_state);
        }
    }

    match latest_state {
        Some(state) => Ok(state),
        None if saw_same_raw_id => Err(ToolError::PaneIdentityMismatch),
        None => Err(ToolError::PaneNotSelected),
    }
}

fn ensure_readable(state: WatchState) -> Result<(), ToolError> {
    match state {
        WatchState::Watched => Ok(()),
        WatchState::Revoked => Err(ToolError::PermissionRevoked),
        WatchState::Unwatched => Err(ToolError::PaneNotSelected),
        WatchState::Stale | WatchState::Suspended => Err(ToolError::CaptureStale),
    }
}

fn ensure_limit(limit: usize) -> Result<(), ToolError> {
    if limit > MAX_TOOL_LINES {
        Err(ToolError::BoundsExceeded {
            max_lines: MAX_TOOL_LINES,
            requested: limit,
        })
    } else {
        Ok(())
    }
}

fn take_latest(mut lines: Vec<CapturedLine>, limit: usize) -> Vec<CapturedLine> {
    if lines.len() > limit {
        lines.drain(0..lines.len() - limit);
    }
    lines
}

fn latest_pane_record<'a>(
    records: &'a [CaptureRecord],
    pane: &PaneIdentity,
) -> Option<&'a CaptureRecord> {
    records.iter().rev().find(|record| record.pane == *pane)
}

fn latest_output_record<'a>(
    records: &'a [CaptureRecord],
    pane: &PaneIdentity,
) -> Option<&'a CaptureRecord> {
    records
        .iter()
        .rev()
        .find(|record| record.pane == *pane && !record.read.lines.is_empty())
}

fn read_output(
    pane: PaneIdentity,
    record: &CaptureRecord,
    lines: Vec<CapturedLine>,
) -> ToolOutput<PaneRead> {
    let content = if lines.is_empty() {
        "no new pane output".to_owned()
    } else {
        lines
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    };
    let cursor = lines
        .last()
        .map_or(record.read.cursor, |line| Cursor::after(line.seq));
    ToolOutput::new(
        content,
        PaneRead {
            pane,
            captured_at_ms: record.captured_at_ms,
            cursor,
            stats: record.read.stats,
            lines,
        },
    )
}

fn pane_key(pane: &PaneIdentity) -> String {
    format!(
        "{}:{}:{}:{}:{}",
        pane.session_id, pane.tab_id, pane.pane_id, pane.generation, pane.fingerprint
    )
}
