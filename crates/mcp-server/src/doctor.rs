use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::store::{CaptureRecord, StoreReader, CAPTURES_FILE, PLUGIN_STATUS_FILE};
use crate::tools::{ToolError, ToolService};

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

#[derive(Debug, Clone)]
pub struct Doctor {
    state_dir: PathBuf,
    token: Option<String>,
}

impl Doctor {
    pub fn new(state_dir: impl Into<PathBuf>, token: Option<String>) -> Self {
        Self {
            state_dir: state_dir.into(),
            token,
        }
    }

    pub fn run(&self) -> DoctorReport {
        let mut checks = Vec::new();
        checks.push(check_state_dir(&self.state_dir));
        checks.push(check_captures_file(&self.state_dir.join(CAPTURES_FILE)));
        checks.push(check_plugin_status_file(
            &self.state_dir.join(PLUGIN_STATUS_FILE),
        ));
        checks.push(check_capture_store(&self.state_dir.join(CAPTURES_FILE)));
        checks.push(check_token_available(self.token.as_deref()));
        checks.push(check_plugin_sync(&self.state_dir, self.token.as_deref()));

        let status = if checks.iter().any(|check| check.status == CheckStatus::Fail) {
            CheckStatus::Fail
        } else if checks.iter().any(|check| check.status == CheckStatus::Warn) {
            CheckStatus::Warn
        } else {
            CheckStatus::Pass
        };

        DoctorReport { status, checks }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorReport {
    pub status: CheckStatus,
    pub checks: Vec<DoctorCheck>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorCheck {
    pub name: String,
    pub status: CheckStatus,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckStatus {
    Pass,
    Warn,
    Fail,
}

fn check_state_dir(path: &Path) -> DoctorCheck {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) => {
            return check(
                "state_dir",
                CheckStatus::Fail,
                format!("state directory is not readable: {error}"),
            )
        }
    };

    if !metadata.file_type().is_dir() {
        return check(
            "state_dir",
            CheckStatus::Fail,
            "state path is not a directory".to_owned(),
        );
    }

    #[cfg(unix)]
    {
        let mode = metadata.permissions().mode() & 0o777;
        if mode & 0o077 != 0 {
            return check(
                "state_dir",
                CheckStatus::Fail,
                format!("state directory is not private: {mode:o}"),
            );
        }
    }

    check(
        "state_dir",
        CheckStatus::Pass,
        "state directory exists and is private".to_owned(),
    )
}

fn check_captures_file(path: &Path) -> DoctorCheck {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) => {
            return check(
                "captures_file",
                CheckStatus::Fail,
                format!("captures file is not readable: {error}"),
            )
        }
    };

    if !metadata.file_type().is_file() {
        return check(
            "captures_file",
            CheckStatus::Fail,
            "captures path is not a regular file".to_owned(),
        );
    }

    #[cfg(unix)]
    {
        let mode = metadata.permissions().mode() & 0o777;
        if mode & 0o077 != 0 {
            return check(
                "captures_file",
                CheckStatus::Fail,
                format!("captures file is not private: {mode:o}"),
            );
        }
    }

    check(
        "captures_file",
        CheckStatus::Pass,
        "captures file exists and is private".to_owned(),
    )
}

fn check_plugin_status_file(path: &Path) -> DoctorCheck {
    match check_private_regular_file(path, "plugin_status_file") {
        Some(check) => check,
        None => check(
            "plugin_status_file",
            CheckStatus::Pass,
            "plugin status file exists and is private".to_owned(),
        ),
    }
}

fn check_capture_store(path: &Path) -> DoctorCheck {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) => {
            return check(
                "capture_store",
                CheckStatus::Fail,
                format!("captures file is not readable: {error}"),
            )
        }
    };

    for line in BufReader::new(file).lines() {
        let line = match line {
            Ok(line) => line,
            Err(error) => {
                return check(
                    "capture_store",
                    CheckStatus::Fail,
                    format!("captures file cannot be read: {error}"),
                )
            }
        };
        if line.trim().is_empty() {
            continue;
        }
        if let Err(error) = serde_json::from_str::<CaptureRecord>(&line) {
            return check(
                "capture_store",
                CheckStatus::Fail,
                format!("captures file contains malformed records: {error}"),
            );
        }
    }

    check(
        "capture_store",
        CheckStatus::Pass,
        "captures file is parseable".to_owned(),
    )
}

fn check_private_regular_file(path: &Path, name: &'static str) -> Option<DoctorCheck> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) => {
            return Some(check(
                name,
                CheckStatus::Fail,
                format!("file is not readable: {error}"),
            ))
        }
    };

    if !metadata.file_type().is_file() {
        return Some(check(
            name,
            CheckStatus::Fail,
            "path is not a regular file".to_owned(),
        ));
    }

    #[cfg(unix)]
    {
        let mode = metadata.permissions().mode() & 0o777;
        if mode & 0o077 != 0 {
            return Some(check(
                name,
                CheckStatus::Fail,
                format!("file is not private: {mode:o}"),
            ));
        }
    }

    None
}

fn check_token_available(token: Option<&str>) -> DoctorCheck {
    if token.is_some_and(|token| !token.is_empty()) {
        check(
            "token_available",
            CheckStatus::Pass,
            "capability token provided".to_owned(),
        )
    } else {
        check(
            "token_available",
            CheckStatus::Fail,
            "provide token argument or ZELLIJ_MCP_TOKEN".to_owned(),
        )
    }
}

fn check_plugin_sync(state_dir: &Path, token: Option<&str>) -> DoctorCheck {
    match ToolService::new(StoreReader::new(state_dir)).get_watch_status(token) {
        Ok(output) => check(
            "plugin_sync",
            CheckStatus::Pass,
            format!(
                "plugin state is fresh with {} capture record(s)",
                output.data.record_count
            ),
        ),
        Err(ToolError::Unauthorized) => check(
            "plugin_sync",
            CheckStatus::Fail,
            "token is missing or invalid".to_owned(),
        ),
        Err(ToolError::CaptureUnavailable) => check(
            "plugin_sync",
            CheckStatus::Warn,
            "plugin has not published fresh state yet".to_owned(),
        ),
        Err(ToolError::CaptureStale) => check(
            "plugin_sync",
            CheckStatus::Fail,
            "plugin state is stale".to_owned(),
        ),
        Err(ToolError::StoreInvalid) => check(
            "plugin_sync",
            CheckStatus::Fail,
            "state store is malformed or unsafe".to_owned(),
        ),
        Err(error) => check(
            "plugin_sync",
            CheckStatus::Fail,
            format!("unexpected tool error: {error:?}"),
        ),
    }
}

fn check(name: &'static str, status: CheckStatus, message: String) -> DoctorCheck {
    DoctorCheck {
        name: name.to_owned(),
        status,
        message,
    }
}
