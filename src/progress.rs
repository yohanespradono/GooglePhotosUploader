use std::io::{IsTerminal, Write};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A simple progress indicator on stderr (safe to use from many threads).
///
/// On a terminal (TTY) it shows a single line updated in place (`\r`);
/// when the output is redirected (not a TTY), it prints periodic lines to avoid spam.
pub struct Progress {
    label: String,
    total: usize,
    done: AtomicUsize,
    enabled: bool,
    tty: bool,
    lock: Mutex<()>,
}

impl Progress {
    pub fn new(label: impl Into<String>, total: usize, enabled: bool) -> Self {
        Self {
            label: label.into(),
            total,
            done: AtomicUsize::new(0),
            enabled,
            tty: std::io::stderr().is_terminal(),
            lock: Mutex::new(()),
        }
    }

    /// Marks one item as done and refreshes the display.
    pub fn inc(&self, current: &str) {
        if !self.enabled {
            return;
        }
        let n = self.done.fetch_add(1, Ordering::SeqCst) + 1;
        let _guard = self.lock.lock().unwrap();
        let mut err = std::io::stderr();
        if self.tty {
            let name = truncate(current, 48);
            let _ = write!(err, "\r\x1b[K{} {}/{} {}", self.label, n, self.total, name);
            let _ = err.flush();
        } else if n == self.total || n.is_multiple_of(25) {
            let _ = writeln!(err, "{} {}/{}", self.label, n, self.total);
        }
    }

    /// Closes the progress line.
    pub fn finish(&self) {
        if !self.enabled {
            return;
        }
        let _guard = self.lock.lock().unwrap();
        let done = self.done.load(Ordering::SeqCst);
        let mut err = std::io::stderr();
        if self.tty {
            let _ = write!(err, "\r\x1b[K{} {}/{} done\n", self.label, done, self.total);
        } else {
            let _ = writeln!(err, "{} done: {}/{}", self.label, done, self.total);
        }
        let _ = err.flush();
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}
