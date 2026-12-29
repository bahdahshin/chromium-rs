// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/dbus/dbus_thread_manager.{h,cc}`.
//!
//! The C++ global instance is a thread-local here, so each thread has its own
//! instance. The C++ class derives from `chromeos::DBusThreadManagerBase`, which
//! is in no crate, and whose constructor creates the D-Bus clients. That part is
//! not here. `IsUsingFakes()` is a method of that base, so it is not here either.
//! Log lines (`VLOG`) are left out.

use std::cell::RefCell;
use std::rc::Rc;

thread_local! {
    static INSTANCE: RefCell<Option<Rc<DBusThreadManager>>> = const { RefCell::new(None) };
}

/// `ash::DBusThreadManager`.
#[derive(Debug)]
pub struct DBusThreadManager {
    _private: (),
}

impl DBusThreadManager {
    fn new() -> Self {
        Self { _private: () }
    }

    /// `DBusThreadManager::Initialize()`. Panics if the instance already
    /// exists (the C++ CHECK).
    pub fn initialize() {
        assert!(
            !Self::is_initialized(),
            "DBusThreadManager::Initialize() called twice"
        );
        INSTANCE.with(|instance| {
            *instance.borrow_mut() = Some(Rc::new(Self::new()));
        });
    }

    /// `DBusThreadManager::IsInitialized()`.
    pub fn is_initialized() -> bool {
        INSTANCE.with(|instance| instance.borrow().is_some())
    }

    /// `DBusThreadManager::Shutdown()`. Panics if there is no instance (the C++
    /// CHECK). The instance is dropped, as the C++ deletes it.
    pub fn shutdown() {
        let taken = INSTANCE.with(|instance| instance.borrow_mut().take());
        assert!(
            taken.is_some(),
            "DBusThreadManager::Shutdown() without Initialize()"
        );
    }

    /// `DBusThreadManager::Get()`. Panics if `initialize()` was not called (the
    /// C++ CHECK).
    pub fn get() -> Rc<Self> {
        INSTANCE
            .with(|instance| instance.borrow().clone())
            .unwrap_or_else(|| panic!("DBusThreadManager::Get() called before Initialize()"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initialize_and_shutdown() {
        DBusThreadManager::initialize();
        assert!(DBusThreadManager::is_initialized());
        let _manager = DBusThreadManager::get();
        DBusThreadManager::shutdown();
        assert!(!DBusThreadManager::is_initialized());
    }

    #[test]
    fn get_before_initialize_panics() {
        let result = std::panic::catch_unwind(DBusThreadManager::get);
        assert!(result.is_err());
    }

    #[test]
    fn shutdown_before_initialize_panics() {
        let result = std::panic::catch_unwind(DBusThreadManager::shutdown);
        assert!(result.is_err());
    }
}
