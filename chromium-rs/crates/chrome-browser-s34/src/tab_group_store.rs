// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/context_hub/tab_group_store/tab_group_store.h`.
//! An abstract interface for the tab group store of Context Hub. It has no
//! implementation in this file; `in_memory_tab_group_store` is not in this
//! crate.

use chromium_base::time::Time;

use crate::tab_group_entry::TabGroupEntry;

/// `TabGroupStore::GetAllGroupsCallback`.
pub type GetAllGroupsCallback = Box<dyn FnOnce(Vec<TabGroupEntry>)>;

/// `TabGroupStore::OperationCallback`: `base::OnceClosure`.
pub type OperationCallback = Box<dyn FnOnce()>;

/// `context_hub::TabGroupStore`.
pub trait TabGroupStore {
    /// Retrieves all stored tab groups via callback.
    fn get_all_groups(&self, callback: GetAllGroupsCallback);

    /// Appends or updates tab groups in the store.
    fn add_all_groups(&mut self, groups: Vec<TabGroupEntry>, callback: OperationCallback);

    /// Purges all tab groups from the store.
    fn delete_all_groups(&mut self, callback: OperationCallback);

    /// Appends or updates a single tab group in the store.
    fn add_or_update_group(&mut self, group: TabGroupEntry, callback: OperationCallback);

    /// Deletes a specific tab group by its ID.
    fn delete_group(&mut self, group_id: &str, callback: OperationCallback);

    /// Removes `tab_id` from all stored groups. Automatically deletes any group
    /// whose remaining tab count drops to 0 (empty group).
    fn prune_tab_from_all_groups(&mut self, tab_id: i64, callback: OperationCallback);

    /// Adds `tab_id` to `group_id` (manual grouping by the user).
    fn add_tab_to_group(&mut self, group_id: &str, tab_id: i64, callback: OperationCallback);

    /// Updates the last accessed timestamp for any group containing `tab_id`.
    fn update_group_timestamp_for_tab(
        &mut self,
        tab_id: i64,
        timestamp: Time,
        callback: OperationCallback,
    );
}
