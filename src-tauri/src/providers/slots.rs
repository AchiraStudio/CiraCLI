//! Who may run now: a limit on agents at once, and one writer per folder, so two
//! agents never change the same files at the same time.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

#[derive(Default)]
pub struct Slots {
    held: Mutex<Vec<Held>>,
    freed: Condvar,
    next: AtomicU64,
}

struct Held {
    ticket: u64,
    /// Set only for runs that may change files.
    folder: Option<String>,
}

/// Held for as long as a run lasts; dropping it lets the next one start.
pub struct Slot {
    slots: Arc<Slots>,
    ticket: u64,
}

impl Drop for Slot {
    fn drop(&mut self) {
        if let Ok(mut held) = self.slots.held.lock() {
            held.retain(|h| h.ticket != self.ticket);
        }
        self.slots.freed.notify_all();
    }
}

/// The same folder however it was spelled.
pub fn folder_key(path: &str) -> String {
    let full = std::fs::canonicalize(path)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| path.to_string());
    full.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

impl Slots {
    fn take(self: &Arc<Self>, held: &mut Vec<Held>, folder: Option<&str>, limit: usize) -> Option<Slot> {
        let room = limit == 0 || held.len() < limit;
        let writer_clash = folder.is_some_and(|f| held.iter().any(|h| h.folder.as_deref() == Some(f)));
        if !room || writer_clash {
            return None;
        }
        let ticket = self.next.fetch_add(1, Ordering::Relaxed);
        held.push(Held { ticket, folder: folder.map(String::from) });
        Some(Slot { slots: self.clone(), ticket })
    }

    pub fn try_acquire(self: &Arc<Self>, folder: Option<&str>, limit: usize) -> Option<Slot> {
        let mut held = self.held.lock().unwrap();
        self.take(&mut held, folder, limit)
    }

    /// Blocks until there is room. `None` if the run was cancelled while waiting.
    pub fn acquire(self: &Arc<Self>, folder: Option<&str>, limit: usize, cancelled: &AtomicBool) -> Option<Slot> {
        let mut held = self.held.lock().unwrap();
        loop {
            if cancelled.load(Ordering::SeqCst) {
                return None;
            }
            if let Some(slot) = self.take(&mut held, folder, limit) {
                return Some(slot);
            }
            // Wakes on release, and now and then to notice a cancellation.
            held = self.freed.wait_timeout(held, Duration::from_millis(300)).unwrap().0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_runs_and_writers() {
        let slots = Arc::new(Slots::default());
        let first = slots.try_acquire(Some("a"), 2).unwrap();
        // A second writer in the same folder waits, a reader does not.
        assert!(slots.try_acquire(Some("a"), 2).is_none());
        let second = slots.try_acquire(None, 2).unwrap();
        assert!(slots.try_acquire(Some("b"), 2).is_none());
        drop(first);
        assert!(slots.try_acquire(Some("a"), 2).is_some());
        drop(second);
        let cancelled = AtomicBool::new(true);
        assert!(slots.acquire(None, 1, &cancelled).is_none());
    }
}
