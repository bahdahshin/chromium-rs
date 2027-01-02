// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/system/system_nudge_pause_manager.h` and `.cc`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::singleton;

/// `ash::ScopedNudgePause`. Its class is in `scoped_nudge_pause.h`, which no
/// crate of this tree has. It calls `pause` on the manager when it is created,
/// and `resume` when it is destroyed.
pub trait ScopedNudgePause {}

/// `ash::SystemNudgePauseManager`.
pub trait SystemNudgePauseManager {
    /// Creates a scoped pause.
    fn create_scoped_pause(&self) -> Box<dyn ScopedNudgePause>;

    /// Stops all nudges from showing up, until [`Self::resume`] is called.
    /// Called by the scoped pause.
    fn pause(&self);

    /// Resumes showing nudges. Called by the scoped pause.
    fn resume(&self);
}

thread_local! {
    static INSTANCE: RefCell<Option<Weak<dyn SystemNudgePauseManager>>> = const { RefCell::new(None) };
}

/// `SystemNudgePauseManager::Get()`: the global manager, or `None`.
pub fn get() -> Option<Rc<dyn SystemNudgePauseManager>> {
    singleton::get(&INSTANCE)
}

/// `SystemNudgePauseManager::SystemNudgePauseManager()`: makes `instance` the
/// global one. The C++ code has `CHECK(!g_instance)`.
///
/// # Panics
///
/// Panics when another manager is alive.
pub fn set_instance(instance: &Rc<dyn SystemNudgePauseManager>) {
    assert!(
        singleton::register(&INSTANCE, instance),
        "SystemNudgePauseManager: an instance exists"
    );
}
