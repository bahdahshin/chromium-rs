// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sessions/content/navigation_task_id.h` and `.cc`: the
//! task ids that are kept with a navigation entry.
//!
//! The C++ class is stored as `base::SupportsUserData::Data` under the key
//! `"task_id_data"`. The Rust entry has one slot for it, exposed by
//! [`NavigationEntryUserData`], so no downcast is needed.

/// The key under which the C++ entry stores the task ids.
pub const TASK_ID_KEY: &str = "task_id_data";

/// Task ids of one navigation. A Task is a collection of navigations. The
/// `id` is set at the first navigation. Going back does not create a new id.
/// `parent_id` is the previous task in a series of navigations. `root_id` is
/// the first task in the series, which is used for task clustering when an
/// intermediate tab is closed.
///
/// All ids are -1 until they are set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NavigationTaskId {
    id: i64,
    parent_id: i64,
    root_id: i64,
}

impl Default for NavigationTaskId {
    fn default() -> Self {
        Self {
            id: -1,
            parent_id: -1,
            root_id: -1,
        }
    }
}

impl NavigationTaskId {
    /// `NavigationTaskId::Get`: the task ids of `entry`. An entry without them
    /// gets a new set, with all ids -1.
    pub fn get(entry: &mut dyn NavigationEntryUserData) -> &mut NavigationTaskId {
        entry
            .task_id_slot()
            .get_or_insert_with(NavigationTaskId::default)
    }

    pub fn id(&self) -> i64 {
        self.id
    }

    pub fn parent_id(&self) -> i64 {
        self.parent_id
    }

    pub fn root_id(&self) -> i64 {
        self.root_id
    }

    pub fn set_id(&mut self, id: i64) {
        self.id = id;
    }

    pub fn set_parent_id(&mut self, parent_id: i64) {
        self.parent_id = parent_id;
    }

    pub fn set_root_id(&mut self, root_id: i64) {
        self.root_id = root_id;
    }
}

/// The user data of a navigation entry, as `base::SupportsUserData` has it.
pub trait NavigationEntryUserData {
    /// The slot that holds the task ids, under [`TASK_ID_KEY`].
    fn task_id_slot(&mut self) -> &mut Option<NavigationTaskId>;
}

#[cfg(test)]
mod tests {
    use super::*;

    // `test_data` of `serialized_navigation_entry_test_helper`.
    const TEST_TASK_ID: i64 = 2;
    const TEST_PARENT_TASK_ID: i64 = 1;
    const TEST_ROOT_TASK_ID: i64 = 0;

    #[derive(Default)]
    struct FakeNavigationEntry {
        task_id: Option<NavigationTaskId>,
    }

    impl NavigationEntryUserData for FakeNavigationEntry {
        fn task_id_slot(&mut self) -> &mut Option<NavigationTaskId> {
            &mut self.task_id
        }
    }

    #[test]
    fn task_id_test() {
        let mut entry = FakeNavigationEntry::default();

        let navigation_task_id = NavigationTaskId::get(&mut entry);
        navigation_task_id.set_id(TEST_TASK_ID);
        navigation_task_id.set_parent_id(TEST_PARENT_TASK_ID);
        navigation_task_id.set_root_id(TEST_ROOT_TASK_ID);
        let cloned_navigation_task_id = *navigation_task_id;

        assert_eq!(TEST_TASK_ID, NavigationTaskId::get(&mut entry).id());
        assert_eq!(
            TEST_PARENT_TASK_ID,
            NavigationTaskId::get(&mut entry).parent_id()
        );
        assert_eq!(
            TEST_ROOT_TASK_ID,
            NavigationTaskId::get(&mut entry).root_id()
        );

        assert_eq!(TEST_TASK_ID, cloned_navigation_task_id.id());
        assert_eq!(TEST_PARENT_TASK_ID, cloned_navigation_task_id.parent_id());
        assert_eq!(TEST_ROOT_TASK_ID, cloned_navigation_task_id.root_id());
    }

    #[test]
    fn new_entry_has_all_ids_unset() {
        let mut entry = FakeNavigationEntry::default();
        let task_id = NavigationTaskId::get(&mut entry);
        assert_eq!(
            (-1, -1, -1),
            (task_id.id(), task_id.parent_id(), task_id.root_id())
        );
    }
}
