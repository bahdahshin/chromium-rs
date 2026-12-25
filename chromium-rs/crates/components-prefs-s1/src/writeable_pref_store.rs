// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `WriteablePrefStore`, from `components/prefs/writeable_pref_store.h`.

use crate::pref_store::PrefStore;
use crate::Value;
use std::collections::BTreeSet;

/// `WriteablePrefStore::PrefWriteFlags::DEFAULT_PREF_WRITE_FLAGS`.
pub const DEFAULT_PREF_WRITE_FLAGS: u32 = 0;
/// `WriteablePrefStore::PrefWriteFlags::LOSSY_PREF_WRITE_FLAG`.
pub const LOSSY_PREF_WRITE_FLAG: u32 = 1 << 1;

/// A `PrefStore` that can change its values. `flags` is a bitmask of the
/// `*_PREF_WRITE_FLAG` constants.
pub trait WriteablePrefStore: PrefStore {
    /// Sets the value for `key`, and notifies observers.
    fn set_value(&self, key: &str, value: Value, flags: u32);

    /// Removes the value for `key`, and notifies observers.
    fn remove_value(&self, key: &str, flags: u32);

    /// Calls `visit` with the stored value for `key` so it can change it, as
    /// `GetMutableValue`. Returns false, and does not call `visit`, if there
    /// is no value for `key`. Call `report_value_changed` after a change.
    fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool;

    /// Notifies observers that the value for `key` changed, even if nothing
    /// did. Needed after a change made through `get_mutable_value`.
    fn report_value_changed(&self, key: &str, flags: u32);

    /// Notifies observers that parts of the value for `key` changed. The
    /// default reports the whole value changed.
    fn report_sub_values_changed(
        &self,
        key: &str,
        _path_components: &BTreeSet<Vec<String>>,
        flags: u32,
    ) {
        self.report_value_changed(key, flags);
    }

    /// Sets the value for `key` without notifying observers.
    fn set_value_silently(&self, key: &str, value: Value, flags: u32);

    /// Clears all preferences whose names start with `prefix`, without
    /// notifying observers.
    fn remove_values_by_prefix_silently(&self, prefix: &str);
}
