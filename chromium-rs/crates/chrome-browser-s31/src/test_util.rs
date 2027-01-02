// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers for the tests of this crate: a temporary directory that is removed
//! when it is dropped, and the wait for the persistent files, as `Wait()` in the
//! C++ fixtures.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use std::time::{SystemTime, UNIX_EPOCH};

use ash_public_s4::persistent_proto::{PersistentMessage, PersistentProto};
use chromium_base::task::TaskQueue;

/// `base::ScopedTempDir`: a new directory, removed with everything in it when
/// the value is dropped.
pub struct ScopedTempDir {
    path: PathBuf,
}

impl ScopedTempDir {
    /// `CreateUniqueTempDir()`.
    pub fn new() -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let name = format!(
            "chrome-browser-s31-{}-{}-{}",
            std::process::id(),
            nanos,
            COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(name);
        fs::create_dir_all(&path).unwrap_or_default();
        Self { path }
    }

    /// `GetPath()`.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Default for ScopedTempDir {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ScopedTempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// `Wait()`: runs `queue` until every job of `proto` is reported.
pub fn wait_for<T: PersistentMessage>(queue: &TaskQueue, proto: &PersistentProto<T>) {
    loop {
        queue.run_until_idle();
        if proto.pending_operations() == 0 {
            break;
        }
        assert!(
            queue.run_until_remote_task(Duration::from_secs(10)),
            "a job was not reported"
        );
    }
}
