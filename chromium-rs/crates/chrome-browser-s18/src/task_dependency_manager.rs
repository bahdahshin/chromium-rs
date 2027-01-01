// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/sync_file_system/drive_backend/task_dependency_manager.h`
//! and `task_dependency_manager.cc`.

use std::collections::{BTreeMap, BTreeSet};

use storage_browser_s1::file_path::FilePath;

use crate::subtree_set::SubtreeSet;

/// `drive_backend::TaskBlocker`: the resources that one task uses.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskBlocker {
    pub exclusive: bool,
    pub app_id: String,
    pub paths: Vec<FilePath>,
    pub file_ids: Vec<String>,
    pub tracker_ids: Vec<i64>,
}

/// Inserts every item, or none of them: on a duplicate, the items inserted
/// so far are removed again.
fn insert_all_or_none<T: Ord + Clone>(items: &[T], container: &mut BTreeSet<T>) -> bool {
    for (index, item) in items.iter().enumerate() {
        if !container.insert(item.clone()) {
            // Revert all successful insertion.
            for done in &items[..index] {
                container.remove(done);
            }
            return false;
        }
    }
    true
}

/// Erases every item of `items` from `container`.
fn erase_container<T: Ord>(items: &[T], container: &mut BTreeSet<T>) {
    for item in items {
        container.remove(item);
    }
}

/// Inserts every path into `paths`, or none of them.
fn insert_paths(paths_to_insert: &[FilePath], paths: &mut SubtreeSet) -> bool {
    for (index, path) in paths_to_insert.iter().enumerate() {
        if !paths.insert(path) {
            for done in &paths_to_insert[..index] {
                paths.erase(done);
            }
            return false;
        }
    }
    true
}

/// `drive_backend::TaskDependencyManager`.
#[derive(Debug)]
pub struct TaskDependencyManager {
    running_task_count: i32,
    running_exclusive_task: bool,
    paths_by_app_id: BTreeMap<String, SubtreeSet>,
    file_ids: BTreeSet<String>,
    tracker_ids: BTreeSet<i64>,
}

impl Default for TaskDependencyManager {
    fn default() -> TaskDependencyManager {
        TaskDependencyManager::new()
    }
}

impl TaskDependencyManager {
    pub fn new() -> TaskDependencyManager {
        TaskDependencyManager {
            running_task_count: 0,
            running_exclusive_task: false,
            paths_by_app_id: BTreeMap::new(),
            file_ids: BTreeSet::new(),
            tracker_ids: BTreeSet::new(),
        }
    }

    /// Inserts `task_blocker` to the collection and returns true if it
    /// completes successfully. Returns false and doesn't modify the collection
    /// if `task_blocker` conflicts with a `task_blocker` that is inserted
    /// before. `None` is a task that blocks nothing.
    ///
    /// Two `TaskBlocker`s conflict if they have a common file ID or tracker
    /// ID, or if they have the same app ID and a path that is an ancestor of,
    /// or a descendant of, a path of the other.
    pub fn insert(&mut self, task_blocker: Option<&TaskBlocker>) -> bool {
        if self.running_exclusive_task {
            return false;
        }

        let Some(task_blocker) = task_blocker else {
            self.running_task_count += 1;
            return true;
        };

        if task_blocker.exclusive {
            if self.running_task_count != 0
                || !self.tracker_ids.is_empty()
                || !self.file_ids.is_empty()
                || !self.paths_by_app_id.is_empty()
            {
                return false;
            }
            self.running_task_count += 1;
            self.running_exclusive_task = true;
            return true;
        }

        if !insert_all_or_none(&task_blocker.tracker_ids, &mut self.tracker_ids) {
            return false;
        }

        if !insert_all_or_none(&task_blocker.file_ids, &mut self.file_ids) {
            erase_container(&task_blocker.tracker_ids, &mut self.tracker_ids);
            return false;
        }

        if !task_blocker.app_id.is_empty() {
            let paths = self
                .paths_by_app_id
                .entry(task_blocker.app_id.clone())
                .or_default();
            if !insert_paths(&task_blocker.paths, paths) {
                if paths.empty() {
                    self.paths_by_app_id.remove(&task_blocker.app_id);
                }
                erase_container(&task_blocker.file_ids, &mut self.file_ids);
                erase_container(&task_blocker.tracker_ids, &mut self.tracker_ids);
                return false;
            }
        }

        self.running_task_count += 1;
        true
    }

    /// Erases a `TaskBlocker` that was inserted. `None` ends a task that
    /// blocked nothing.
    ///
    /// # Panics
    ///
    /// Panics where the C++ `CHECK`s fail: a call without a matching insert,
    /// or an exclusive task that ends while other tasks still hold resources.
    pub fn erase(&mut self, task_blocker: Option<&TaskBlocker>) {
        self.running_task_count -= 1;
        assert!(
            0 <= self.running_task_count,
            "TaskDependencyManager: erase without insert"
        );
        let Some(task_blocker) = task_blocker else {
            return;
        };

        if task_blocker.exclusive {
            assert!(
                self.running_exclusive_task,
                "TaskDependencyManager: no exclusive task is running"
            );
            assert!(self.paths_by_app_id.is_empty());
            assert!(self.file_ids.is_empty());
            assert!(self.tracker_ids.is_empty());
            assert_eq!(self.running_task_count, 0);

            self.running_exclusive_task = false;
            return;
        }

        if !task_blocker.app_id.is_empty() {
            let paths = self
                .paths_by_app_id
                .entry(task_blocker.app_id.clone())
                .or_default();
            for path in &task_blocker.paths {
                paths.erase(path);
            }
            if paths.empty() {
                self.paths_by_app_id.remove(&task_blocker.app_id);
            }
        }

        erase_container(&task_blocker.file_ids, &mut self.file_ids);
        erase_container(&task_blocker.tracker_ids, &mut self.tracker_ids);
    }
}

impl Drop for TaskDependencyManager {
    /// # Panics
    ///
    /// Panics if a task still holds resources, as the C++ destructor `CHECK`s.
    fn drop(&mut self) {
        assert!(self.paths_by_app_id.is_empty());
        assert!(self.file_ids.is_empty());
        assert!(self.tracker_ids.is_empty());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `base::FilePath::NormalizePathSeparators` on POSIX.
    fn make_path(path: &str) -> FilePath {
        FilePath::from_utf8_unsafe(path).normalize_path_separators()
    }

    fn insert_path(manager: &mut TaskDependencyManager, app_id: &str, path: &str) -> bool {
        let blocker = TaskBlocker {
            app_id: app_id.to_string(),
            paths: vec![make_path(path)],
            ..TaskBlocker::default()
        };
        manager.insert(Some(&blocker))
    }

    fn erase_path(manager: &mut TaskDependencyManager, app_id: &str, path: &str) {
        let blocker = TaskBlocker {
            app_id: app_id.to_string(),
            paths: vec![make_path(path)],
            ..TaskBlocker::default()
        };
        manager.erase(Some(&blocker));
    }

    fn insert_exclusive_task(manager: &mut TaskDependencyManager) -> bool {
        let blocker = TaskBlocker {
            exclusive: true,
            ..TaskBlocker::default()
        };
        manager.insert(Some(&blocker))
    }

    fn erase_exclusive_task(manager: &mut TaskDependencyManager) {
        let blocker = TaskBlocker {
            exclusive: true,
            ..TaskBlocker::default()
        };
        manager.erase(Some(&blocker));
    }

    #[test]
    fn basic_test() {
        let mut manager = TaskDependencyManager::new();
        let blocker = TaskBlocker {
            app_id: "app_id".to_string(),
            paths: vec![make_path("/folder/file")],
            file_ids: vec!["file_id".to_string()],
            tracker_ids: vec![100],
            ..TaskBlocker::default()
        };

        assert!(manager.insert(Some(&blocker)));
        assert!(!manager.insert(Some(&blocker)));

        manager.erase(Some(&blocker));

        assert!(manager.insert(Some(&blocker)));

        manager.erase(Some(&blocker));
    }

    #[test]
    fn blocks_ancestor_and_descendant() {
        let mut manager = TaskDependencyManager::new();

        assert!(insert_path(
            &mut manager,
            "app_id",
            "/ancestor/parent/self/child/descendant"
        ));
        assert!(!insert_path(&mut manager, "app_id", "/ancestor"));
        assert!(!insert_path(&mut manager, "app_id", "/ancestor/parent"));
        assert!(!insert_path(
            &mut manager,
            "app_id",
            "/ancestor/parent/self"
        ));
        assert!(!insert_path(
            &mut manager,
            "app_id",
            "/ancestor/parent/self/child"
        ));
        assert!(!insert_path(
            &mut manager,
            "app_id",
            "/ancestor/parent/self/child/descendant"
        ));

        assert!(insert_path(
            &mut manager,
            "another_app_id",
            "/ancestor/parent/self"
        ));
        erase_path(&mut manager, "another_app_id", "/ancestor/parent/self");

        assert!(insert_path(&mut manager, "app_id", "/file"));
        erase_path(&mut manager, "app_id", "/file");

        erase_path(
            &mut manager,
            "app_id",
            "/ancestor/parent/self/child/descendant",
        );
    }

    #[test]
    fn exclusive_task() {
        let mut manager = TaskDependencyManager::new();

        assert!(insert_path(&mut manager, "app_id", "/foo/bar"));
        assert!(!insert_exclusive_task(&mut manager));
        erase_path(&mut manager, "app_id", "/foo/bar");

        assert!(insert_exclusive_task(&mut manager));
        assert!(!insert_path(&mut manager, "app_id", "/foo/bar"));
        erase_exclusive_task(&mut manager);

        assert!(insert_path(&mut manager, "app_id", "/foo/bar"));
        erase_path(&mut manager, "app_id", "/foo/bar");
    }

    #[test]
    fn permissive_task() {
        let mut manager = TaskDependencyManager::new();

        assert!(manager.insert(None));
        assert!(insert_path(&mut manager, "app_id", "/foo/bar"));
        assert!(!insert_exclusive_task(&mut manager));
        erase_path(&mut manager, "app_id", "/foo/bar");

        assert!(!insert_exclusive_task(&mut manager));
        manager.erase(None);
        assert!(insert_exclusive_task(&mut manager));

        assert!(!manager.insert(None));

        erase_exclusive_task(&mut manager);
    }

    #[test]
    fn failed_insert_leaves_no_ids_behind() {
        let mut manager = TaskDependencyManager::new();
        let first = TaskBlocker {
            file_ids: vec!["f1".to_string()],
            tracker_ids: vec![1],
            ..TaskBlocker::default()
        };
        assert!(manager.insert(Some(&first)));

        // Tracker 2 is free, but file "f1" is taken, so nothing stays inserted.
        let second = TaskBlocker {
            file_ids: vec!["f1".to_string()],
            tracker_ids: vec![2],
            ..TaskBlocker::default()
        };
        assert!(!manager.insert(Some(&second)));

        // Tracker 2 was not kept, so a task with only tracker 2 succeeds.
        let third = TaskBlocker {
            tracker_ids: vec![2],
            ..TaskBlocker::default()
        };
        assert!(manager.insert(Some(&third)));
        manager.erase(Some(&third));
        manager.erase(Some(&first));
    }
}
