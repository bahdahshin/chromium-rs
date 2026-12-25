// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/backend_cleanup_tracker.{h,cc}`.
//!
//! A `BackendCleanupTracker` exists for each cache directory that is being
//! cleaned up. A second backend for the same directory waits: its retry
//! closure runs when the first tracker is dropped.
//!
//! The C++ registry is process-wide and guarded by a lock. Here there is one
//! per thread, since the closures are not `Send`. So two threads that use the
//! same directory do not wait for each other. Use a directory on one thread.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::external::{OnceClosure, SequencedTaskRunner};

/// A callback that waits for a cleanup, with the runner that posts it.
type PostCleanupCallback = (Rc<dyn SequencedTaskRunner>, OnceClosure);

thread_local! {
    /// `TrackerMap`: the directories that have a tracker, each with the
    /// callbacks that wait for it. The `raw_ptr` to the tracker in C++ has no
    /// use here, since the entry is removed when the tracker is dropped.
    static ALL_TRACKERS: RefCell<HashMap<PathBuf, Vec<PostCleanupCallback>>> =
        RefCell::new(HashMap::new());
}

/// `GetAllTrackers`: runs `f` on the registry of this thread.
fn get_all_trackers<R>(f: impl FnOnce(&mut HashMap<PathBuf, Vec<PostCleanupCallback>>) -> R) -> R {
    ALL_TRACKERS.with(|all| f(&mut all.borrow_mut()))
}

/// `disk_cache::BackendCleanupTracker`.
pub struct BackendCleanupTracker {
    path: PathBuf,
    // The callbacks that wait for this tracker are kept in the registry, so
    // that they are all posted when the tracker is dropped.
}

impl BackendCleanupTracker {
    /// `TryCreate`. Returns a tracker if no other tracker has `path`. Otherwise
    /// `retry_closure` is added to the callbacks of that tracker, and `None`
    /// is returned. `runner` is the current sequence, which posts the retry.
    pub fn try_create(
        path: &Path,
        runner: Rc<dyn SequencedTaskRunner>,
        retry_closure: OnceClosure,
    ) -> Option<Rc<BackendCleanupTracker>> {
        get_all_trackers(|all| {
            if let Some(callbacks) = all.get_mut(path) {
                callbacks.push((runner, retry_closure));
                None
            } else {
                all.insert(path.to_path_buf(), Vec::new());
                Some(Rc::new(BackendCleanupTracker {
                    path: path.to_path_buf(),
                }))
            }
        })
    }

    /// `AddPostCleanupCallback`: `cb` is posted with `runner` when this
    /// tracker is dropped.
    pub fn add_post_cleanup_callback(&self, runner: Rc<dyn SequencedTaskRunner>, cb: OnceClosure) {
        self.add_post_cleanup_callback_impl(runner, cb);
    }

    /// `AddPostCleanupCallbackImpl`.
    fn add_post_cleanup_callback_impl(&self, runner: Rc<dyn SequencedTaskRunner>, cb: OnceClosure) {
        get_all_trackers(|all| {
            // The entry exists while this tracker is alive. If it does not,
            // the callback has nothing to wait for, and it is posted at once.
            match all.get_mut(&self.path) {
                Some(callbacks) => callbacks.push((runner, cb)),
                None => runner.post_task(cb),
            }
        });
    }
}

impl Drop for BackendCleanupTracker {
    /// `~BackendCleanupTracker`. Removes the entry, then posts the waiting
    /// callbacks from the last to the first, as C++ does.
    fn drop(&mut self) {
        let callbacks = get_all_trackers(|all| all.remove(&self.path));
        if let Some(callbacks) = callbacks {
            for (runner, cb) in callbacks.into_iter().rev() {
                runner.post_task(cb);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A runner that runs each task at once, on the same thread.
    struct ImmediateRunner;

    impl SequencedTaskRunner for ImmediateRunner {
        fn post_task(&self, task: OnceClosure) {
            task();
        }
    }

    /// A runner that keeps the tasks, so that the test can see the order.
    #[derive(Default)]
    struct RecordingRunner {
        tasks: RefCell<Vec<OnceClosure>>,
    }

    impl SequencedTaskRunner for RecordingRunner {
        fn post_task(&self, task: OnceClosure) {
            self.tasks.borrow_mut().push(task);
        }
    }

    #[test]
    fn distinct_path() {
        let runner: Rc<dyn SequencedTaskRunner> = Rc::new(ImmediateRunner);
        let a = BackendCleanupTracker::try_create(
            Path::new("/cache/a"),
            runner.clone(),
            Box::new(|| {}),
        );
        let b = BackendCleanupTracker::try_create(Path::new("/cache/b"), runner, Box::new(|| {}));
        assert!(a.is_some());
        assert!(b.is_some());
    }

    #[test]
    fn same_path_waits_for_the_first_tracker() {
        let recorder = Rc::new(RecordingRunner::default());
        let runner: Rc<dyn SequencedTaskRunner> = recorder.clone();
        let tracker = BackendCleanupTracker::try_create(
            Path::new("/cache/same"),
            runner.clone(),
            Box::new(|| {}),
        );
        assert!(tracker.is_some());

        let retried = Rc::new(RefCell::new(false));
        let flag = retried.clone();
        let second = BackendCleanupTracker::try_create(
            Path::new("/cache/same"),
            runner,
            Box::new(move || *flag.borrow_mut() = true),
        );
        assert!(second.is_none());
        assert!(!*retried.borrow());

        // Dropping the first tracker posts the retry.
        drop(tracker);
        let tasks: Vec<OnceClosure> = recorder.tasks.borrow_mut().drain(..).collect();
        assert_eq!(1, tasks.len());
        for task in tasks {
            task();
        }
        assert!(*retried.borrow());
    }

    #[test]
    fn callbacks_are_posted_in_reverse_order() {
        let recorder = Rc::new(RecordingRunner::default());
        let runner: Rc<dyn SequencedTaskRunner> = recorder.clone();
        let tracker = BackendCleanupTracker::try_create(
            Path::new("/cache/order"),
            runner.clone(),
            Box::new(|| {}),
        );
        let order = Rc::new(RefCell::new(Vec::new()));
        for i in 0..3 {
            let order = order.clone();
            if let Some(tracker) = &tracker {
                tracker.add_post_cleanup_callback(
                    runner.clone(),
                    Box::new(move || order.borrow_mut().push(i)),
                );
            }
        }
        drop(tracker);
        let tasks: Vec<OnceClosure> = recorder.tasks.borrow_mut().drain(..).collect();
        for task in tasks {
            task();
        }
        assert_eq!(vec![2, 1, 0], *order.borrow());
    }
}
