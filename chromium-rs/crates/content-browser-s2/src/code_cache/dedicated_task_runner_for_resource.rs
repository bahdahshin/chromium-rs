// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/code_cache/dedicated_task_runner_for_resource.{h,cc}`.
//!
//! Each path gets one dedicated thread while at least one handle for it is
//! alive. The thread stops when the last handle is dropped. A handle that is
//! moved out (`std::mem::take`) is null, as the moved-from object in the C++.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

/// A unit of work for a task runner.
pub type Task = Box<dyn FnOnce() + Send + 'static>;

/// `base::TaskTraits`, as far as the dedicated thread uses them.
///
/// A dedicated std thread has no scheduling priority to set, so the traits are
/// kept and not applied.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TaskTraits {
    pub may_block: bool,
}

/// `base::SingleThreadTaskRunner` on its own dedicated thread. Tasks run in
/// the order they are posted. The thread ends when the runner is dropped.
pub struct SingleThreadTaskRunner {
    sender: Mutex<Option<Sender<Task>>>,
}

impl SingleThreadTaskRunner {
    fn new(_traits: TaskTraits) -> Self {
        let (sender, receiver) = mpsc::channel::<Task>();
        // The thread is detached: it ends once the channel is closed and its
        // queued tasks have run. It is not joined, since a task on it may drop
        // a handle and take the registry lock.
        let _ = std::thread::Builder::new()
            .name("dedicated-resource-runner".to_owned())
            .spawn(move || {
                for task in receiver {
                    task();
                }
            });
        Self {
            sender: Mutex::new(Some(sender)),
        }
    }

    /// `PostTask`: queues `task` on the dedicated thread. Returns false if the
    /// runner has no thread any more.
    pub fn post_task(&self, task: Task) -> bool {
        let sender = lock(&self.sender);
        match sender.as_ref() {
            Some(sender) => sender.send(task).is_ok(),
            None => false,
        }
    }
}

impl Drop for SingleThreadTaskRunner {
    fn drop(&mut self) {
        // Closing the channel ends the thread once its queued tasks have run.
        lock(&self.sender).take();
    }
}

/// One path's entry in the registry.
struct Entry {
    task_runner: Arc<SingleThreadTaskRunner>,
    ref_count: usize,
}

/// `PathTaskRunnerMap`: maps paths to dedicated task runners, shared by every
/// handle for the same path.
#[derive(Default)]
struct PathTaskRunnerMap {
    map: HashMap<PathBuf, Entry>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn path_task_runner_map() -> &'static Mutex<PathTaskRunnerMap> {
    static INSTANCE: OnceLock<Mutex<PathTaskRunnerMap>> = OnceLock::new();
    INSTANCE.get_or_init(|| Mutex::new(PathTaskRunnerMap::default()))
}

impl PathTaskRunnerMap {
    /// `Acquire(traits, path)`: reuses the runner of `path`, or starts one, and
    /// counts one more reference.
    fn acquire(&mut self, traits: TaskTraits, path: &Path) -> Arc<SingleThreadTaskRunner> {
        let entry = self.map.entry(path.to_path_buf()).or_insert_with(|| Entry {
            task_runner: Arc::new(SingleThreadTaskRunner::new(traits)),
            ref_count: 0,
        });
        entry.ref_count += 1;
        Arc::clone(&entry.task_runner)
    }

    /// `Release(path)`: drops one reference. The runner is removed with its
    /// last reference.
    ///
    /// # Panics
    ///
    /// Panics if `path` has no runner (`CHECK` in the C++).
    fn release(&mut self, path: &Path) {
        let Some(entry) = self.map.get_mut(path) else {
            panic!("CHECK failed: no task runner for path");
        };
        entry.ref_count -= 1;
        if entry.ref_count == 0 {
            // Dropping the entry drops the last runner, which ends its thread.
            self.map.remove(path);
        }
    }
}

/// `content::DedicatedTaskRunnerForResource`.
#[derive(Default)]
pub struct DedicatedTaskRunnerForResource {
    task_runner: Option<Arc<SingleThreadTaskRunner>>,
    path: PathBuf,
}

impl DedicatedTaskRunnerForResource {
    /// `Acquire(traits, path)`: the task runner for `path`. The same traits
    /// must be given for one `path`.
    pub fn acquire(traits: TaskTraits, path: &Path) -> Self {
        let task_runner = lock(path_task_runner_map()).acquire(traits, path);
        Self::from_parts(task_runner, path.to_path_buf())
    }

    /// `DedicatedTaskRunnerForResource(task_runner, path)`, the private
    /// constructor: the handle holds a reference that is already counted.
    fn from_parts(task_runner: Arc<SingleThreadTaskRunner>, path: PathBuf) -> Self {
        Self {
            task_runner: Some(task_runner),
            path,
        }
    }

    /// `is_null()`: true for a default or moved-from handle.
    pub fn is_null(&self) -> bool {
        self.task_runner.is_none()
    }

    /// `task_runner()`: the runner, or `None` for a null handle.
    pub fn task_runner(&self) -> Option<&Arc<SingleThreadTaskRunner>> {
        self.task_runner.as_ref()
    }

    /// `Reset()`: releases the runner and clears the path.
    fn reset(&mut self) {
        if self.task_runner.take().is_some() {
            lock(path_task_runner_map()).release(&self.path);
        }
        self.path.clear();
    }
}

impl Drop for DedicatedTaskRunnerForResource {
    /// `~DedicatedTaskRunnerForResource()`.
    fn drop(&mut self) {
        self.reset();
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use super::*;

    fn traits() -> TaskTraits {
        TaskTraits { may_block: true }
    }

    /// A unique path under the system temp directory of this test process.
    fn test_path(name: &str) -> PathBuf {
        std::env::temp_dir()
            .join(format!("dedicated-task-runner-{}", std::process::id()))
            .join(name)
    }

    #[test]
    fn basic() {
        let path = test_path("test_path");
        let handle1 = DedicatedTaskRunnerForResource::acquire(traits(), &path);
        assert!(!handle1.is_null());
        assert!(handle1.task_runner().is_some());

        // Acquire again with same path -> should be same runner.
        let handle2 = DedicatedTaskRunnerForResource::acquire(traits(), &path);
        assert!(same_runner(&handle1, &handle2));

        // Acquire with different path -> should be different runner.
        let path2 = test_path("test_path2");
        let handle3 = DedicatedTaskRunnerForResource::acquire(traits(), &path2);
        assert!(!same_runner(&handle1, &handle3));
    }

    #[test]
    fn lifetime() {
        let path = test_path("lifetime_path");
        let raw_runner: Arc<SingleThreadTaskRunner>;
        {
            let handle = DedicatedTaskRunnerForResource::acquire(traits(), &path);
            raw_runner = Arc::clone(handle.task_runner().must_runner());
        }
        // The handle went out of scope and released the runner. Acquire again
        // creates a new runner.
        let handle2 = DedicatedTaskRunnerForResource::acquire(traits(), &path);
        let new_runner = handle2.task_runner().must_runner();
        assert!(!Arc::ptr_eq(&raw_runner, new_runner));
    }

    #[test]
    fn move_semantics() {
        let path = test_path("move_path");
        let mut handle1 = DedicatedTaskRunnerForResource::acquire(traits(), &path);
        let runner1 = Arc::clone(handle1.task_runner().must_runner());

        // Move construction: the moved-from handle is null.
        let mut handle2 = std::mem::take(&mut handle1);
        assert!(handle1.is_null());
        assert!(Arc::ptr_eq(&runner1, handle2.task_runner().must_runner()));

        // Move assignment.
        let mut handle3 =
            DedicatedTaskRunnerForResource::acquire(traits(), &test_path("other_path"));
        assert!(!handle3.is_null());
        handle3 = std::mem::take(&mut handle2);
        assert!(handle2.is_null());
        assert!(Arc::ptr_eq(&runner1, handle3.task_runner().must_runner()));
    }

    #[test]
    fn posted_tasks_run_in_order_on_the_dedicated_thread() {
        let path = test_path("order_path");
        let handle = DedicatedTaskRunnerForResource::acquire(traits(), &path);
        let (tx, rx) = std::sync::mpsc::channel::<u32>();
        for i in 0..3 {
            let tx = tx.clone();
            let runner = handle.task_runner().must_runner();
            assert!(runner.post_task(Box::new(move || {
                let _ = tx.send(i);
            })));
        }
        let received: Vec<u32> = (0..3).filter_map(|_| rx.recv().ok()).collect();
        assert_eq!(received, vec![0, 1, 2]);
    }

    fn same_runner(a: &DedicatedTaskRunnerForResource, b: &DedicatedTaskRunnerForResource) -> bool {
        match (a.task_runner(), b.task_runner()) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }

    trait MustSome<T> {
        fn must_runner(self) -> T;
    }

    impl<T> MustSome<T> for Option<T> {
        fn must_runner(self) -> T {
            match self {
                Some(value) => value,
                None => panic!("expected a task runner"),
            }
        }
    }
}
