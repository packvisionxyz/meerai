use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::ChildStderr;

pub const MAX_TAIL_LINES: usize = 200;
pub const MAX_TAIL_CHARS: usize = 8 * 1024;

#[derive(Clone, Debug, Default)]
pub struct StderrTail {
    lines: Arc<Mutex<VecDeque<String>>>,
}

impl StderrTail {
    pub fn spawn(stream: ChildStderr) -> Self {
        let tail = Self::default();
        let sink = tail.clone();
        tokio::spawn(async move {
            let mut reader = BufReader::new(stream).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                sink.push(line);
            }
        });
        tail
    }

    pub fn push(&self, line: String) {
        let mut lines = self.lock();
        lines.push_back(line);
        while lines.len() > MAX_TAIL_LINES {
            lines.pop_front();
        }
        while lines.len() > 1 && total_chars(&lines) > MAX_TAIL_CHARS {
            lines.pop_front();
        }
    }

    pub fn snapshot(&self) -> Option<String> {
        let lines = self.lock();
        if lines.is_empty() {
            return None;
        }
        Some(lines.iter().cloned().collect::<Vec<_>>().join("\n"))
    }

    pub fn suffix(&self) -> String {
        match self.snapshot() {
            Some(tail) => format!("\n--- stderr (last {MAX_TAIL_LINES} lines) ---\n{tail}"),
            None => String::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, VecDeque<String>> {
        self.lines
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

fn total_chars(lines: &VecDeque<String>) -> usize {
    lines.iter().map(|line| line.chars().count() + 1).sum()
}
