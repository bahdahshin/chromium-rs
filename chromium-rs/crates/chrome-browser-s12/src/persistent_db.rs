// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/chromebox_for_meetings/artemis/persistent_db.{h,cc}`.
//!
//! The C++ class is a stub: its methods return the default value, do nothing,
//! and report a size of 0, until the storage is written (b/322505142). The
//! port does the same. The `virtual` methods are the trait
//! [`PersistentDbOps`], whose default bodies are the ones of the C++.
//!
//! The singleton is per thread, as the C++ is used from one sequence. The
//! sequence checker is left out.

use std::cell::RefCell;
use std::rc::Rc;

/// The methods of `PersistentDb` that a subclass may override. The database
/// is a mapping of ints to ints.
pub trait PersistentDbOps {
    /// `GetValueFromKey(key, default_value)`.
    fn get_value_from_key(&mut self, key: i32, default_value: i32) -> i32 {
        let _ = key;
        default_value
    }

    /// `SaveValueToKey(key, value)`.
    fn save_value_to_key(&mut self, key: i32, value: i32) {
        let _ = (key, value);
    }

    /// `DeleteKeyIfExists(key)`.
    fn delete_key_if_exists(&mut self, key: i32) {
        let _ = key;
    }

    /// `GetSize()`.
    fn get_size(&self) -> usize {
        0
    }
}

/// `PersistentDb`: the persistent cache that assists crash recovery.
#[derive(Debug, Default)]
pub struct PersistentDb;

impl PersistentDb {
    /// `PersistentDb()`.
    pub fn new() -> Self {
        PersistentDb
    }
}

impl PersistentDbOps for PersistentDb {}

/// The singleton. The slot and the database are separate cells, so that the
/// slot is not borrowed while the caller's code runs (see [`with_db`]).
type SharedDb = Rc<RefCell<Box<dyn PersistentDbOps>>>;

thread_local! {
    static PERSISTENT_DB: RefCell<Option<SharedDb>> = const { RefCell::new(None) };
}

/// `PersistentDb::Initialize()`.
///
/// # Panics
///
/// Panics if the database was already initialized, as `CHECK` does.
pub fn initialize() {
    initialize_for_testing(Box::new(PersistentDb::new()));
}

/// `PersistentDb::InitializeForTesting(db)`. The database is owned by the
/// singleton from now on.
///
/// # Panics
///
/// Panics if the database was already initialized.
pub fn initialize_for_testing(db: Box<dyn PersistentDbOps>) {
    PERSISTENT_DB.with(|cell| {
        let mut slot = cell.borrow_mut();
        assert!(slot.is_none(), "PersistentDb is already initialized");
        *slot = Some(Rc::new(RefCell::new(db)));
    });
}

/// `PersistentDb::Shutdown()`: deletes the database.
///
/// # Panics
///
/// Panics if the database was not initialized.
pub fn shutdown() {
    let taken = PERSISTENT_DB.with(|cell| cell.borrow_mut().take());
    // The database is dropped here, outside the borrow of the slot.
    assert!(taken.is_some(), "PersistentDb is not initialized");
}

/// `PersistentDb::ShutdownForTesting()`. The database is dropped here.
///
/// # Panics
///
/// Panics if the database was not initialized.
pub fn shutdown_for_testing() {
    shutdown();
}

/// `PersistentDb::IsInitialized()`.
pub fn is_initialized() -> bool {
    PERSISTENT_DB.with(|cell| cell.borrow().is_some())
}

/// `PersistentDb::Get()`: runs `f` with the database.
///
/// The slot is released before `f` runs, so `f` may call [`is_initialized`]
/// or [`shutdown`]. A call of `with_db` from inside `f` panics, because the
/// database is already borrowed.
///
/// # Panics
///
/// Panics if the database was not initialized, as `CHECK` does.
pub fn with_db<R>(f: impl FnOnce(&mut dyn PersistentDbOps) -> R) -> R {
    let shared = PERSISTENT_DB.with(|cell| cell.borrow().clone());
    let Some(shared) = shared else {
        panic!("PersistentDb::Get() called before Initialize()");
    };
    let mut db = shared.borrow_mut();
    f(db.as_mut())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A database that keeps the values that are saved, as a test double of
    /// the C++ subclass.
    #[derive(Default)]
    struct Recording {
        values: Vec<(i32, i32)>,
    }

    impl PersistentDbOps for Recording {
        fn get_value_from_key(&mut self, key: i32, default_value: i32) -> i32 {
            self.values
                .iter()
                .rev()
                .find(|(k, _)| *k == key)
                .map_or(default_value, |(_, v)| *v)
        }

        fn save_value_to_key(&mut self, key: i32, value: i32) {
            self.values.push((key, value));
        }

        fn delete_key_if_exists(&mut self, key: i32) {
            self.values.retain(|(k, _)| *k != key);
        }

        fn get_size(&self) -> usize {
            self.values.len()
        }
    }

    #[test]
    fn stub_database_returns_defaults_and_stores_nothing() {
        initialize();
        assert!(is_initialized());
        with_db(|db| {
            assert_eq!(db.get_value_from_key(1, 7), 7);
            db.save_value_to_key(1, 9);
            assert_eq!(db.get_value_from_key(1, 7), 7);
            db.delete_key_if_exists(1);
            assert_eq!(db.get_size(), 0);
        });
        shutdown();
        assert!(!is_initialized());
    }

    #[test]
    fn saved_values_are_read_back() {
        initialize_for_testing(Box::new(Recording::default()));
        with_db(|db| {
            db.save_value_to_key(1, 10);
            db.save_value_to_key(2, 20);
            db.save_value_to_key(1, 11);
            assert_eq!(db.get_value_from_key(1, 0), 11);
            assert_eq!(db.get_value_from_key(3, -1), -1);
            assert_eq!(db.get_size(), 3);
            db.delete_key_if_exists(1);
            assert_eq!(db.get_value_from_key(1, 0), 0);
            assert_eq!(db.get_size(), 1);
        });
        shutdown_for_testing();
        assert!(!is_initialized());
    }

    #[test]
    fn the_database_can_be_used_from_inside_with_db() {
        initialize();
        with_db(|db| {
            // The slot is not borrowed here, so the singleton can be asked.
            assert!(is_initialized());
            db.save_value_to_key(1, 1);
        });
        shutdown();
    }

    #[test]
    #[should_panic(expected = "already initialized")]
    fn initialize_twice_panics() {
        initialize();
        initialize();
    }

    #[test]
    #[should_panic(expected = "before Initialize")]
    fn get_before_initialize_panics() {
        with_db(|_| {});
    }

    #[test]
    #[should_panic(expected = "not initialized")]
    fn shutdown_before_initialize_panics() {
        shutdown();
    }
}
