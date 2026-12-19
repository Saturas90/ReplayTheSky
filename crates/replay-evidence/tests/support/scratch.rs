use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

// The parent test harness records a returned error before this guard drops.
pub struct Scratch(pub PathBuf, pub(super) bool);

impl Scratch {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("replay-db-{}-{id}", std::process::id()));
        if let Err(error) = fs::create_dir(&path) {
            panic!("cannot create test directory {}: {error}", path.display());
        }
        Self(path, false)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            let message = format!("cannot remove test directory {}: {error}", self.0.display());
            let primary_error = self.1;
            if !primary_error && !std::thread::panicking() {
                panic!("{message}");
            }
            // Preserve the original failure even if stderr is unavailable.
            let _ = writeln!(io::stderr(), "{message}");
        }
    }
}
