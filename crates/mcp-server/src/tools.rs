use std::collections::hash_map::DefaultHasher;
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::io;

use serde::{Deserialize, Serialize};
use zellij_mcp_shared::{
    BufferStats, CapturedLine, Cursor, PaneIdentity, PluginPermissionState, PluginStatus,
    WatchRequestStatus, WatchState,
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
        let plugin = self
            .store
            .read_plugin_status(token)
            .map_err(ToolError::from_store_error)?;
        let records = self.read_records(token).unwrap_or_default();
        Ok(ToolOutput::new(
            format!(
                "plugin is fresh; permissions: {:?}; {} watched pane(s); {} capture record(s) available",
                plugin.permission,
                plugin.watched_count,
                records.len()
            ),
            WatchStatus {
                fresh: true,
                permission: plugin.permission,
                pane_count: plugin.pane_count,
                record_count: records.len(),
                watched_count: plugin.watched_count,
                plugin,
            },
        ))
    }

    pub fn list_watched_panes(&self, token: Option<&str>) -> ToolResult<WatchedPanes> {
        let records = self.read_records(token)?;
        let panes = watched_panes_from_records(&records);
        let content = watched_panes_content(&panes);
        Ok(ToolOutput::new(content, WatchedPanes { panes }))
    }

    pub fn read_pane_snapshot_by_ref(
        &self,
        token: Option<&str>,
        pane_ref: &str,
        limit: usize,
    ) -> ToolResult<PaneRead> {
        ensure_limit(limit)?;
        let records = self.read_records(token)?;
        let pane = resolve_pane_ref(&records, pane_ref)?;
        self.read_pane_snapshot_from_records(&records, &pane, limit)
    }

    pub fn read_pane_events_by_ref(
        &self,
        token: Option<&str>,
        pane_ref: &str,
        cursor: Cursor,
        limit: usize,
    ) -> ToolResult<PaneRead> {
        ensure_limit(limit)?;
        let records = self.read_records(token)?;
        let pane = resolve_pane_ref(&records, pane_ref)?;
        self.read_pane_events_from_records(&records, &pane, cursor, limit)
    }

    pub fn get_watch_request_status(&self, token: Option<&str>) -> ToolResult<WatchRequestStatus> {
        let status = match self.store.read_watch_request_status(token) {
            Ok(status) => status,
            Err(error) if error.kind() == io::ErrorKind::NotFound => WatchRequestStatus {
                request_id: String::new(),
                tab_id: None,
                pane_id: None,
                requester: "local MCP client".to_owned(),
                label: String::new(),
                requested_at_ms: 0,
                updated_at_ms: 0,
                state: zellij_mcp_shared::WatchRequestState::NoRequest,
                message: "no active watch request".to_owned(),
            },
            Err(error) => return Err(ToolError::from_store_error(error)),
        };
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
        self.read_pane_snapshot_from_records(&records, pane, limit)
    }

    fn read_pane_snapshot_from_records(
        &self,
        records: &[CaptureRecord],
        pane: &PaneIdentity,
        limit: usize,
    ) -> ToolResult<PaneRead> {
        let state = pane_state(&records, pane)?;
        ensure_readable(state)?;

        let Some(state_record) = latest_pane_record(&records, pane) else {
            return Err(ToolError::PaneNotSelected);
        };
        let lines = snapshot_lines(
            records,
            pane,
            state_record.consent_epoch,
            state_record.read.stats,
        );
        let lines = take_latest(lines, limit);
        Ok(read_output(pane.clone(), state_record, lines))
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
        self.read_pane_events_from_records(&records, pane, cursor, limit)
    }

    fn read_pane_events_from_records(
        &self,
        records: &[CaptureRecord],
        pane: &PaneIdentity,
        cursor: Cursor,
        limit: usize,
    ) -> ToolResult<PaneRead> {
        let state = pane_state(&records, pane)?;
        ensure_readable(state)?;

        let mut matching_records = records
            .iter()
            .filter(|record| record.pane == *pane)
            .filter(|record| record.consent_epoch == latest_consent_epoch(records, pane))
            .peekable();
        if matching_records.peek().is_none() {
            return Err(ToolError::PaneNotSelected);
        }

        let stats = latest_epoch_stats(records, pane);
        if cursor.after_seq > 0 && stats.oldest_seq > 0 && cursor.after_seq < stats.oldest_seq {
            return Err(ToolError::StaleCursor {
                oldest_seq: stats.oldest_seq,
                newest_seq: stats.newest_seq,
            });
        }
        if cursor.after_seq > stats.newest_seq {
            return Err(ToolError::StaleCursor {
                oldest_seq: stats.oldest_seq,
                newest_seq: stats.newest_seq,
            });
        }

        if limit == 0 {
            let Some(record) = latest_pane_record(records, pane) else {
                return Err(ToolError::PaneNotSelected);
            };
            return Ok(read_output(pane.clone(), record, Vec::new()));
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
        let plugin = self
            .store
            .read_plugin_status_allow_stale(token)
            .map_err(ToolError::from_store_error)?;
        let mut records = self
            .store
            .read_recent(token, STORE_READ_LIMIT)
            .map_err(ToolError::from_store_error)?;
        if plugin.watched_count == 0 {
            for record in &mut records {
                if record.watch_state == WatchState::Watched {
                    record.watch_state = WatchState::Unwatched;
                }
            }
        }
        Ok(records)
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
    pub permission: PluginPermissionState,
    pub pane_count: usize,
    pub record_count: usize,
    pub watched_count: usize,
    pub plugin: PluginStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchedPanes {
    pub panes: Vec<WatchedPaneSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchedPaneSummary {
    pub pane_ref: String,
    pub pane: PaneIdentity,
    pub consent_epoch: u64,
    pub watch_state: WatchState,
    pub captured_at_ms: u64,
    pub stats: BufferStats,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneRead {
    pub pane: PaneIdentity,
    pub consent_epoch: u64,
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
    StaleCursor { oldest_seq: u64, newest_seq: u64 },
    RequestPending,
    BoundsExceeded { max_lines: usize, requested: usize },
    StoreInvalid,
}

impl ToolError {
    fn from_store_error(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::PermissionDenied => Self::Unauthorized,
            io::ErrorKind::AlreadyExists => Self::RequestPending,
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
            pane_ref: pane_ref(&record.pane),
            pane: record.pane.clone(),
            consent_epoch: record.consent_epoch,
            watch_state: record.watch_state,
            captured_at_ms: record.captured_at_ms,
            stats: record.read.stats,
        })
        .collect()
}

fn watched_panes_content(panes: &[WatchedPaneSummary]) -> String {
    if panes.is_empty() {
        return "0 watched pane(s)".to_owned();
    }

    let mut lines = vec![format!("{} watched pane(s):", panes.len())];
    for pane in panes {
        lines.push(format!(
            "- pane_ref: {} | tab: {} | pane: {} | state: {:?} | newest_seq: {} | retained_events: {}",
            pane.pane_ref,
            pane.pane.tab_id,
            pane.pane.pane_id,
            pane.watch_state,
            pane.stats.newest_seq,
            pane.stats.retained_events
        ));
    }
    lines.push("Use pane_ref with read_pane_snapshot or read_pane_events.".to_owned());
    lines.join("\n")
}

fn resolve_pane_ref(
    records: &[CaptureRecord],
    requested_ref: &str,
) -> Result<PaneIdentity, ToolError> {
    let mut latest_by_ref: BTreeMap<String, &CaptureRecord> = BTreeMap::new();
    for record in records {
        latest_by_ref.insert(pane_ref(&record.pane), record);
    }

    let record = latest_by_ref
        .get(requested_ref)
        .ok_or(ToolError::PaneNotSelected)?;
    ensure_readable(record.watch_state)?;
    Ok(record.pane.clone())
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

fn snapshot_lines(
    records: &[CaptureRecord],
    pane: &PaneIdentity,
    consent_epoch: u64,
    stats: BufferStats,
) -> Vec<CapturedLine> {
    let mut lines_by_seq = BTreeMap::new();
    for record in records {
        if record.pane != *pane || record.consent_epoch != consent_epoch {
            continue;
        }
        for line in &record.read.lines {
            if stats.oldest_seq > 0 && line.seq < stats.oldest_seq {
                continue;
            }
            if stats.newest_seq > 0 && line.seq > stats.newest_seq {
                continue;
            }
            lines_by_seq.insert(line.seq, line.clone());
        }
    }
    lines_by_seq.into_values().collect()
}

fn latest_consent_epoch(records: &[CaptureRecord], pane: &PaneIdentity) -> u64 {
    latest_pane_record(records, pane).map_or(0, |record| record.consent_epoch)
}

fn latest_epoch_stats(records: &[CaptureRecord], pane: &PaneIdentity) -> BufferStats {
    let consent_epoch = latest_consent_epoch(records, pane);
    records
        .iter()
        .rev()
        .find(|record| record.pane == *pane && record.consent_epoch == consent_epoch)
        .map_or(
            BufferStats {
                oldest_seq: 0,
                newest_seq: 0,
                dropped_events: 0,
                retained_events: 0,
                retained_bytes: 0,
                truncated: false,
            },
            |record| record.read.stats,
        )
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
            consent_epoch: record.consent_epoch,
            captured_at_ms: record.captured_at_ms,
            cursor,
            stats: record.read.stats,
            lines,
        },
    )
}

fn pane_key(pane: &PaneIdentity) -> String {
    format!(
        "{}:{}:{}:{:?}:{}:{}",
        pane.session_id, pane.tab_id, pane.pane_id, pane.kind, pane.generation, pane.fingerprint
    )
}

fn pane_ref(pane: &PaneIdentity) -> String {
    let mut hasher = DefaultHasher::new();
    pane_key(pane).hash(&mut hasher);
    format!("pane-{:016x}", hasher.finish())
}
