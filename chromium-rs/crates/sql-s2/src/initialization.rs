// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sql/initialization.{h,cc}`.

use std::sync::{Mutex, MutexGuard};

/// The SQLite calls that `EnsureSqliteInitialized` makes. The caller supplies
/// them: `sqlite3_initialize` and `EnsureVfsWrapper` (`sql/vfs_wrapper.h`, not
/// in this crate).
pub trait SqliteInitializer {
    /// `sqlite3_initialize()`. Called once per process.
    fn initialize(&self);
    /// `EnsureVfsWrapper()`. Called on every call that asks for a wrapper.
    fn ensure_vfs_wrapper(&self);
}

/// `static bool first_call` in `EnsureSqliteInitialized`. The lock is
/// `sqlite_init_lock`, and it is held for the whole call, as in C++.
static SQLITE_INIT: Mutex<bool> = Mutex::new(true);

/// Locks [`SQLITE_INIT`], also after another thread panicked while it held the
/// lock. The state is a flag, so it is still usable.
fn lock_sqlite_init() -> MutexGuard<'static, bool> {
    SQLITE_INIT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// `sql::EnsureSqliteInitialized(bool create_wrapper)`: calls
/// `sqlite3_initialize` once, and creates the VFS wrapper if `create_wrapper`.
pub fn ensure_sqlite_initialized(create_wrapper: bool, sqlite: &dyn SqliteInitializer) {
    let mut first_call = lock_sqlite_init();
    if *first_call {
        sqlite.initialize();
        *first_call = false;
    }
    if create_wrapper {
        sqlite.ensure_vfs_wrapper();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[derive(Default)]
    struct Counts {
        initialize: Cell<u32>,
        wrapper: Cell<u32>,
    }

    impl SqliteInitializer for Counts {
        fn initialize(&self) {
            self.initialize.set(self.initialize.get() + 1);
        }
        fn ensure_vfs_wrapper(&self) {
            self.wrapper.set(self.wrapper.get() + 1);
        }
    }

    #[test]
    fn wrapper_is_created_only_when_asked() {
        let counts = Counts::default();
        ensure_sqlite_initialized(false, &counts);
        assert_eq!(counts.wrapper.get(), 0);
        ensure_sqlite_initialized(true, &counts);
        assert_eq!(counts.wrapper.get(), 1);
    }
}
