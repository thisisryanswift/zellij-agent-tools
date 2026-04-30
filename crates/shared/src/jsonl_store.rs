use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

pub fn append_bounded_jsonl(path: &Path, lines: &[String], max_records: usize) -> io::Result<()> {
    if lines.is_empty() {
        return Ok(());
    }

    append_jsonl_records(path, lines)?;

    compact_jsonl_records(path, max_records)
}

pub fn append_jsonl_records(path: &Path, lines: &[String]) -> io::Result<()> {
    if lines.is_empty() {
        return Ok(());
    }

    let mut file = OpenOptions::new().append(true).open(path)?;
    for line in lines {
        writeln!(file, "{line}")?;
    }
    file.flush()
}

pub fn compact_jsonl_records(path: &Path, max_records: usize) -> io::Result<()> {
    let data = fs::read_to_string(path)?;
    let lines = data
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect::<Vec<_>>();

    if lines.len() <= max_records {
        return Ok(());
    }

    let retained = &lines[lines.len() - max_records..];
    let mut compacted = retained.join("\n");
    compacted.push('\n');
    let temporary_path = path.with_extension(format!(
        "{}.tmp",
        path.extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or("jsonl")
    ));
    fs::write(&temporary_path, compacted)?;
    #[cfg(unix)]
    fs::set_permissions(&temporary_path, fs::Permissions::from_mode(0o600))?;
    fs::rename(temporary_path, path)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use super::*;

    fn temp_path(name: &str) -> std::path::PathBuf {
        let id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::ZERO)
            .as_nanos();
        std::env::temp_dir().join(format!("zellij-mcp-{name}-{id}.jsonl"))
    }

    #[test]
    fn append_bounded_jsonl_retains_latest_records() {
        let path = temp_path("bounded");
        fs::write(&path, "").unwrap();

        append_bounded_jsonl(
            &path,
            &["one".to_owned(), "two".to_owned(), "three".to_owned()],
            2,
        )
        .unwrap();

        let data = fs::read_to_string(&path).unwrap();
        assert_eq!(data, "two\nthree\n");
        let _ = fs::remove_file(path);
    }

    #[test]
    fn append_bounded_jsonl_preserves_under_limit_records() {
        let path = temp_path("under-limit");
        fs::write(&path, "existing\n").unwrap();

        append_bounded_jsonl(&path, &["new".to_owned()], 3).unwrap();

        let data = fs::read_to_string(&path).unwrap();
        assert_eq!(data, "existing\nnew\n");
        let _ = fs::remove_file(path);
    }

    #[test]
    fn append_jsonl_records_does_not_compact() {
        let path = temp_path("append-only");
        fs::write(&path, "one\ntwo\n").unwrap();

        append_jsonl_records(&path, &["three".to_owned(), "four".to_owned()]).unwrap();

        let data = fs::read_to_string(&path).unwrap();
        assert_eq!(data, "one\ntwo\nthree\nfour\n");
        let _ = fs::remove_file(path);
    }

    #[test]
    fn compact_jsonl_records_replaces_file_and_removes_temporary_file() {
        let path = temp_path("compact-atomic");
        fs::write(&path, "one\ntwo\nthree\n").unwrap();

        compact_jsonl_records(&path, 2).unwrap();

        let data = fs::read_to_string(&path).unwrap();
        assert_eq!(data, "two\nthree\n");
        assert!(!path.with_extension("jsonl.tmp").exists());
        let _ = fs::remove_file(path);
    }
}
