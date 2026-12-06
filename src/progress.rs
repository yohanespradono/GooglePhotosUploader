use std::io::{IsTerminal, Write};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Progress indicator sederhana ke stderr (aman untuk dipakai dari banyak thread).
///
/// Di terminal (TTY) menampilkan satu baris yang diperbarui di tempat (`\r`);
/// jika output dialihkan (bukan TTY), mencetak baris berkala agar tidak spam.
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

    /// Menandai satu item selesai dan memperbarui tampilan.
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

    /// Menutup baris progress.
    pub fn finish(&self) {
        if !self.enabled {
            return;
        }
        let _guard = self.lock.lock().unwrap();
        let done = self.done.load(Ordering::SeqCst);
        let mut err = std::io::stderr();
        if self.tty {
            let _ = write!(
                err,
                "\r\x1b[K{} {}/{} selesai\n",
                self.label, done, self.total
            );
        } else {
            let _ = writeln!(err, "{} selesai: {}/{}", self.label, done, self.total);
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
