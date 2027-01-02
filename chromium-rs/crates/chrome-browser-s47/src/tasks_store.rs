// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/launchpad/tasks_store.h` and `.cc`.
//!
//! The C++ store is a `base::LRUCache` of tasks keyed by task ID. The LRU
//! cache of `chrome-browser-s42` has no mutable lookup that keeps the order,
//! so [`TasksStore::update_task_status`] rebuilds the order of the entries
//! around the changed one. The result is the same order as the C++ `Peek`.

use chrome_browser_s16::launchpad_features::MAX_TASKS_CACHE_SIZE;
use chrome_browser_s25::launchpad_task::{LaunchpadTask, TaskStatus};
use chrome_browser_s42::lru_cache::LruCache;
use chromium_base::feature::FeatureList;

/// In-memory store for [`LaunchpadTask`] items backed by an LRU cache.
/// `launchpad::TasksStore`.
pub struct TasksStore {
    entries: LruCache<String, LaunchpadTask>,
}

impl TasksStore {
    /// `TasksStore::TasksStore()`. The size of the cache is the
    /// `MaxTasksCacheSize` parameter of the launchpad feature.
    pub fn new(features: &FeatureList) -> Self {
        Self {
            entries: LruCache::new(MAX_TASKS_CACHE_SIZE.get(features)),
        }
    }

    /// Adds or replaces multiple tasks in the store, preserving the order of
    /// `tasks` from most-recently-used to least-recently-used. Tasks with an
    /// empty `id` are ignored. Calls `callback` with `true`.
    /// `TasksStore::AddAllTasks`.
    pub fn add_all_tasks(&mut self, tasks: &[LaunchpadTask], callback: impl FnOnce(bool)) {
        for task in tasks.iter().rev() {
            if task.id.is_empty() {
                continue;
            }
            self.entries.put(task.id.clone(), task.clone());
        }
        callback(true);
    }

    /// Updates the status of the task with `task_id` in the store without
    /// changing its LRU order. Calls `callback` with the task's prior status
    /// (which equals `status` if unchanged), or `None` if `task_id` is empty or
    /// not in the store. `TasksStore::UpdateTaskStatus`.
    pub fn update_task_status(
        &mut self,
        task_id: &str,
        status: TaskStatus,
        callback: impl FnOnce(Option<TaskStatus>),
    ) {
        if task_id.is_empty() {
            callback(None);
            return;
        }
        let Some(previous) = self
            .entries
            .peek(&task_id.to_string())
            .map(|task| task.status)
        else {
            callback(None);
            return;
        };
        // Keep the order: read every entry from the most recently used one,
        // then put them back from the least recently used one.
        let mut ordered: Vec<(String, LaunchpadTask)> = self
            .entries
            .iter()
            .map(|(id, task)| (id.clone(), task.clone()))
            .collect();
        for (id, task) in &mut ordered {
            if id.as_str() == task_id {
                task.status = status;
            }
        }
        self.entries.clear();
        for (id, task) in ordered.into_iter().rev() {
            self.entries.put(id, task);
        }
        callback(Some(previous));
    }

    /// Clears all tasks from the store. Calls `callback`. `TasksStore::Clear`.
    pub fn clear(&mut self, callback: impl FnOnce()) {
        self.entries.clear();
        callback();
    }

    /// Retrieves all tasks currently stored in the store from most-recently-used
    /// to least-recently-used, and passes them to `callback`.
    /// `TasksStore::GetAllTasks`.
    pub fn get_all_tasks(&self, callback: impl FnOnce(Vec<LaunchpadTask>)) {
        let result: Vec<LaunchpadTask> =
            self.entries.iter().map(|(_, task)| task.clone()).collect();
        callback(result);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrome_browser_s16::launchpad_features::LAUNCHPAD;
    use chrome_browser_s25::launchpad_task::{
        ActionPayload, GmailReference, HumanAction, LaunchpadAction, SourceReference,
    };
    use url_parse_s1::gurl;

    /// `TasksStoreTest`: a store with the default feature list.
    fn new_store() -> TasksStore {
        TasksStore::new(&FeatureList::default())
    }

    fn add(store: &mut TasksStore, tasks: &[LaunchpadTask]) -> bool {
        let mut result = false;
        store.add_all_tasks(tasks, |success| result = success);
        result
    }

    fn all_tasks(store: &TasksStore) -> Vec<LaunchpadTask> {
        let mut result = Vec::new();
        store.get_all_tasks(|tasks| result = tasks);
        result
    }

    fn task_with_id(id: &str) -> LaunchpadTask {
        LaunchpadTask {
            id: id.to_string(),
            ..LaunchpadTask::default()
        }
    }

    fn update(store: &mut TasksStore, id: &str, status: TaskStatus) -> Option<Option<TaskStatus>> {
        let mut result = None;
        store.update_task_status(id, status, |previous| result = Some(previous));
        result
    }

    #[test]
    fn add_all_tasks_and_get_tasks() {
        let mut store = new_store();
        assert!(all_tasks(&store).is_empty());

        let task1 = LaunchpadTask {
            id: "task_1".to_string(),
            title: "Task 1".to_string(),
            source_references: vec![SourceReference::Gmail(GmailReference {
                url: gurl("https://mail.google.com/123"),
                subject: "Test Subject".to_string(),
            })],
            actions: vec![LaunchpadAction {
                label: "Check in".to_string(),
                payload: ActionPayload::HumanAction(HumanAction {
                    target_url: gurl("https://example.com/check-in"),
                }),
            }],
            ..LaunchpadTask::default()
        };
        let task2 = LaunchpadTask {
            id: "task_2".to_string(),
            title: "Task 2".to_string(),
            ..LaunchpadTask::default()
        };
        assert!(add(&mut store, &[task1, task2]));

        let tasks = all_tasks(&store);
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0].id, "task_1");
        assert_eq!(tasks[0].title, "Task 1");
        assert_eq!(tasks[0].status, TaskStatus::Active);
        assert_eq!(tasks[0].source_references.len(), 1);
        assert_eq!(tasks[0].actions.len(), 1);
        assert_eq!(tasks[0].actions[0].label, "Check in");
        match &tasks[0].actions[0].payload {
            ActionPayload::HumanAction(human) => {
                assert_eq!(human.target_url, gurl("https://example.com/check-in"));
            }
            other => panic!("unexpected payload: {other:?}"),
        }
        assert_eq!(tasks[1].id, "task_2");
        assert_eq!(tasks[1].title, "Task 2");
    }

    #[test]
    fn add_all_tasks_skips_empty_id() {
        let mut store = new_store();
        let empty_id_task = LaunchpadTask {
            title: "Missing ID".to_string(),
            ..LaunchpadTask::default()
        };
        let valid_task = LaunchpadTask {
            id: "task_1".to_string(),
            title: "Valid Task".to_string(),
            ..LaunchpadTask::default()
        };
        assert!(add(&mut store, &[empty_id_task, valid_task]));

        let tasks = all_tasks(&store);
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].id, "task_1");
        assert_eq!(tasks[0].title, "Valid Task");
    }

    #[test]
    fn add_all_tasks_replaces_existing_tasks() {
        let mut store = new_store();
        let task1 = LaunchpadTask {
            id: "1".to_string(),
            title: "Original Title".to_string(),
            description: "Original Description".to_string(),
            importance_score: 0.9,
            ..LaunchpadTask::default()
        };
        assert!(add(&mut store, &[task1]));

        let task1_new = LaunchpadTask {
            id: "1".to_string(),
            title: "Replaced Title".to_string(),
            ..LaunchpadTask::default()
        };
        assert!(add(&mut store, &[task1_new]));

        let tasks = all_tasks(&store);
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].id, "1");
        assert_eq!(tasks[0].title, "Replaced Title");
        assert_eq!(tasks[0].description, "");
        assert_eq!(tasks[0].importance_score, 0.0);
    }

    #[test]
    fn evicts_least_recently_used_when_exceeding_max_capacity() {
        let mut store = new_store();
        let max_capacity = MAX_TASKS_CACHE_SIZE.get(&FeatureList::default());
        let tasks_to_add: Vec<LaunchpadTask> = (0..=max_capacity)
            .map(|i| task_with_id(&format!("task_{i}")))
            .collect();
        assert!(add(&mut store, &tasks_to_add));

        let tasks = all_tasks(&store);
        assert_eq!(tasks.len(), max_capacity);
        assert_eq!(tasks.first().map(|t| t.id.as_str()), Some("task_0"));
        assert_eq!(
            tasks.last().map(|t| t.id.clone()),
            Some(format!("task_{}", max_capacity - 1))
        );
    }

    #[test]
    fn respects_custom_max_tasks_cache_size_feature_param() {
        let mut features = FeatureList::default();
        features.set_enabled(&LAUNCHPAD, true);
        features.set_param(&LAUNCHPAD, "MaxTasksCacheSize", "2");
        let mut custom_store = TasksStore::new(&features);
        let tasks_to_add = [
            task_with_id("task_1"),
            task_with_id("task_2"),
            task_with_id("task_3"),
        ];
        assert!(add(&mut custom_store, &tasks_to_add));

        let tasks = all_tasks(&custom_store);
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0].id, "task_1");
        assert_eq!(tasks[1].id, "task_2");
    }

    #[test]
    fn clear_store() {
        let mut store = new_store();
        assert!(add(&mut store, &[task_with_id("1"), task_with_id("2")]));

        let mut cleared = false;
        store.clear(|| cleared = true);
        assert!(cleared);
        assert!(all_tasks(&store).is_empty());
    }

    #[test]
    fn update_task_status_updates_status_and_preserves_order() {
        let mut store = new_store();
        let task1 = LaunchpadTask {
            id: "task_1".to_string(),
            title: "Task 1".to_string(),
            status: TaskStatus::Active,
            ..LaunchpadTask::default()
        };
        let task2 = LaunchpadTask {
            id: "task_2".to_string(),
            title: "Task 2".to_string(),
            description: "Description 2".to_string(),
            importance_score: 0.75,
            status: TaskStatus::Active,
            actions: vec![LaunchpadAction {
                label: "Open".to_string(),
                payload: ActionPayload::HumanAction(HumanAction {
                    target_url: gurl("https://example.com/2"),
                }),
            }],
            ..LaunchpadTask::default()
        };
        assert!(add(&mut store, &[task1, task2]));

        // Updating task_2 should preserve its non-status fields and LRU order.
        assert_eq!(
            update(&mut store, "task_2", TaskStatus::Completed),
            Some(Some(TaskStatus::Active))
        );
        // Re-applying the same status returns the unchanged status without
        // altering order.
        assert_eq!(
            update(&mut store, "task_2", TaskStatus::Completed),
            Some(Some(TaskStatus::Completed))
        );

        let tasks = all_tasks(&store);
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0].id, "task_1");
        assert_eq!(tasks[0].status, TaskStatus::Active);
        assert_eq!(tasks[1].id, "task_2");
        assert_eq!(tasks[1].title, "Task 2");
        assert_eq!(tasks[1].description, "Description 2");
        assert_eq!(tasks[1].importance_score, 0.75);
        assert_eq!(tasks[1].status, TaskStatus::Completed);
        assert_eq!(tasks[1].actions.len(), 1);

        // Transition through dismissed and back to active.
        assert_eq!(
            update(&mut store, "task_2", TaskStatus::Dismissed),
            Some(Some(TaskStatus::Completed))
        );
        let dismissed = all_tasks(&store);
        assert_eq!(dismissed.len(), 2);
        assert_eq!(dismissed[1].status, TaskStatus::Dismissed);

        assert_eq!(
            update(&mut store, "task_2", TaskStatus::Active),
            Some(Some(TaskStatus::Dismissed))
        );
        let active = all_tasks(&store);
        assert_eq!(active.len(), 2);
        assert_eq!(active[0].id, "task_1");
        assert_eq!(active[1].id, "task_2");
        assert_eq!(active[1].status, TaskStatus::Active);
    }

    #[test]
    fn update_task_status_returns_none_for_empty_or_missing_id() {
        let mut store = new_store();
        assert_eq!(
            update(&mut store, "task_1", TaskStatus::Completed),
            Some(None)
        );

        let task1 = LaunchpadTask {
            id: "task_1".to_string(),
            title: "Task 1".to_string(),
            ..LaunchpadTask::default()
        };
        assert!(add(&mut store, &[task1]));

        assert_eq!(update(&mut store, "", TaskStatus::Completed), Some(None));
        assert_eq!(
            update(&mut store, "unknown_task", TaskStatus::Dismissed),
            Some(None)
        );

        let tasks = all_tasks(&store);
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].status, TaskStatus::Active);
    }
}
