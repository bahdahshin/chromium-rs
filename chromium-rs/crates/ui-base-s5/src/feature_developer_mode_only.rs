// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `extensions::GetCurrentDeveloperMode` and `SetCurrentDeveloperMode`: the
//! developer mode of each context, kept in one map shared by all threads.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

static DEVELOPER_MODE_MAP: Mutex<BTreeMap<i32, bool>> = Mutex::new(BTreeMap::new());

/// Locks the map. A poisoned lock still holds a valid map, so it is used.
fn lock_map() -> MutexGuard<'static, BTreeMap<i32, bool>> {
    DEVELOPER_MODE_MAP
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Returns the developer mode of `context_id`. Unknown contexts are not in
/// developer mode.
pub fn get_current_developer_mode(context_id: i32) -> bool {
    lock_map().get(&context_id).copied().unwrap_or(false)
}

/// Sets the developer mode of `context_id`.
pub fn set_current_developer_mode(context_id: i32, current_developer_mode: bool) {
    lock_map().insert(context_id, current_developer_mode);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_context_is_not_in_developer_mode() {
        assert!(!get_current_developer_mode(-4242));
    }

    #[test]
    fn set_then_get() {
        set_current_developer_mode(9001, true);
        assert!(get_current_developer_mode(9001));
        set_current_developer_mode(9001, false);
        assert!(!get_current_developer_mode(9001));
    }
}
