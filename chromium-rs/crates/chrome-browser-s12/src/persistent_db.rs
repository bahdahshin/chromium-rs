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

thread_local! {
    static PERSISTENT_DB: RefCell<Option<Box<dyn PersistentDbOps>>> = const { RefCell::new(None) };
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
        *slot = Some(db);
    });
}

/// `PersistentDb::Shutdown()`: deletes the database.
///
/// # Panics
///
/// Panics if the database was not initialized.
pub fn shutdown() {
    PERSISTENT_DB.with(|cell| {
        let taken = cell.borrow_mut().take();
        assert!(taken.is_some(), "PersistentDb is not initialized");
    });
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
/// # Panics
///
/// Panics if the database was not initialized, as `CHECK` does.
pub fn with_db<R>(f: impl FnOnce(&mut dyn PersistentDbOps) -> R) -> R {
    PERSISTENT_DB.with(|cell| {
        let mut slot = cell.borrow_mut();
        match slot.as_mut() {
            Some(db) => f(db.as_mut()),
            None => panic!("PersistentDb::Get() called before Initialize()"),
        }
    })
}
