use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::protocol::Cursor;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BufferBounds {
    pub max_events: usize,
    pub max_line_bytes: usize,
}

impl BufferBounds {
    pub const fn new(max_events: usize, max_line_bytes: usize) -> Self {
        Self {
            max_events,
            max_line_bytes,
        }
    }
}

impl Default for BufferBounds {
    fn default() -> Self {
        Self {
            max_events: 256,
            max_line_bytes: 8 * 1024,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapturedLine {
    pub seq: u64,
    pub text: String,
    pub truncated: bool,
    pub original_byte_len: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BufferStats {
    pub oldest_seq: u64,
    pub newest_seq: u64,
    pub dropped_events: u64,
    pub retained_events: usize,
    pub retained_bytes: usize,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BufferRead {
    pub lines: Vec<CapturedLine>,
    pub cursor: Cursor,
    pub stats: BufferStats,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BufferError {
    StaleCursor { oldest_seq: u64, newest_seq: u64 },
}

#[derive(Debug, Clone)]
pub struct OutputBuffer {
    bounds: BufferBounds,
    next_seq: u64,
    dropped_events: u64,
    lines: VecDeque<CapturedLine>,
}

impl OutputBuffer {
    pub fn new(bounds: BufferBounds) -> Self {
        Self {
            bounds,
            next_seq: 1,
            dropped_events: 0,
            lines: VecDeque::new(),
        }
    }

    pub fn append_line(&mut self, line: impl AsRef<str>) -> Cursor {
        let line = bounded_line(line.as_ref(), self.bounds.max_line_bytes);
        let seq = self.next_seq;
        self.next_seq += 1;
        self.lines.push_back(CapturedLine {
            seq,
            text: line.text,
            truncated: line.truncated,
            original_byte_len: line.original_byte_len,
        });

        while self.lines.len() > self.bounds.max_events {
            self.lines.pop_front();
            self.dropped_events += 1;
        }

        Cursor::after(seq)
    }

    pub fn read_after(&self, cursor: Cursor) -> Result<BufferRead, BufferError> {
        let stats = self.stats();
        if cursor.after_seq > 0 && stats.oldest_seq > 0 && cursor.after_seq < stats.oldest_seq {
            return Err(BufferError::StaleCursor {
                oldest_seq: stats.oldest_seq,
                newest_seq: stats.newest_seq,
            });
        }

        let lines: Vec<CapturedLine> = self
            .lines
            .iter()
            .filter(|line| line.seq > cursor.after_seq)
            .cloned()
            .collect();
        let cursor = Cursor::after(lines.last().map_or(cursor.after_seq, |line| line.seq));

        Ok(BufferRead {
            lines,
            cursor,
            stats,
        })
    }

    pub fn stats(&self) -> BufferStats {
        let retained_bytes = self.lines.iter().map(|line| line.text.len()).sum();
        BufferStats {
            oldest_seq: self.lines.front().map_or(0, |line| line.seq),
            newest_seq: self.lines.back().map_or(0, |line| line.seq),
            dropped_events: self.dropped_events,
            retained_events: self.lines.len(),
            retained_bytes,
            truncated: self.dropped_events > 0 || self.lines.iter().any(|line| line.truncated),
        }
    }
}

fn bounded_line(line: &str, max_line_bytes: usize) -> CapturedLineParts {
    if line.len() <= max_line_bytes {
        return CapturedLineParts {
            text: line.to_owned(),
            truncated: false,
            original_byte_len: line.len(),
        };
    }

    let mut end = max_line_bytes;
    while !line.is_char_boundary(end) {
        end -= 1;
    }

    CapturedLineParts {
        text: line[..end].to_owned(),
        truncated: true,
        original_byte_len: line.len(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CapturedLineParts {
    text: String,
    truncated: bool,
    original_byte_len: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_read_returns_only_newer_lines() {
        let mut buffer = OutputBuffer::new(BufferBounds::new(10, 80));
        buffer.append_line("first");
        let cursor = buffer.append_line("second");
        buffer.append_line("third");

        let read = buffer.read_after(cursor).unwrap();

        assert_eq!(read.lines.len(), 1);
        assert_eq!(read.lines[0].text, "third");
        assert_eq!(read.cursor, Cursor::after(3));
    }

    #[test]
    fn empty_buffer_returns_valid_empty_metadata() {
        let buffer = OutputBuffer::new(BufferBounds::new(10, 80));

        let read = buffer.read_after(Cursor::start()).unwrap();

        assert!(read.lines.is_empty());
        assert_eq!(read.cursor, Cursor::start());
        assert_eq!(read.stats.oldest_seq, 0);
        assert_eq!(read.stats.newest_seq, 0);
        assert_eq!(read.stats.retained_events, 0);
    }

    #[test]
    fn retention_drops_oldest_lines_and_reports_truncation() {
        let mut buffer = OutputBuffer::new(BufferBounds::new(2, 80));
        buffer.append_line("one");
        buffer.append_line("two");
        buffer.append_line("three");

        let read = buffer.read_after(Cursor::start()).unwrap();

        assert_eq!(
            read.lines
                .iter()
                .map(|line| line.text.as_str())
                .collect::<Vec<_>>(),
            vec!["two", "three"]
        );
        assert_eq!(read.stats.oldest_seq, 2);
        assert_eq!(read.stats.newest_seq, 3);
        assert_eq!(read.stats.dropped_events, 1);
        assert!(read.stats.truncated);
    }

    #[test]
    fn long_lines_are_truncated_on_utf8_boundaries() {
        let mut buffer = OutputBuffer::new(BufferBounds::new(10, 5));
        buffer.append_line("abcdéfg");

        let read = buffer.read_after(Cursor::start()).unwrap();
        let line = &read.lines[0];

        assert_eq!(line.text, "abcd");
        assert!(line.truncated);
        assert_eq!(line.original_byte_len, "abcdéfg".len());
        assert!(read.stats.truncated);
    }

    #[test]
    fn stale_cursor_returns_recovery_metadata() {
        let mut buffer = OutputBuffer::new(BufferBounds::new(2, 80));
        let stale = buffer.append_line("one");
        buffer.append_line("two");
        buffer.append_line("three");

        let error = buffer.read_after(stale).unwrap_err();

        assert_eq!(
            error,
            BufferError::StaleCursor {
                oldest_seq: 2,
                newest_seq: 3,
            }
        );
    }
}
