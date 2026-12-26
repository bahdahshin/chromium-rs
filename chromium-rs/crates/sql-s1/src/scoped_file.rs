// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/blob/scoped_file.h` and `scoped_file.cc`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The part of `base::TaskRunner` that [`ScopedFile`] uses: it runs a task later,
/// on the thread of the runner.
pub trait TaskRunner: Send + Sync {
    /// `PostTask`: runs `task` later.
    fn post_task(&self, task: Box<dyn FnOnce() + Send>);
}

/// A callback that runs when the file is scoped out. It gets the path.
pub type ScopeOutCallback = Box<dyn FnOnce(&Path)>;

/// `base::DeleteFile(path)` without recursion: removes a file, or an empty
/// directory. Returns whether it worked.
fn delete_file(path: &Path) -> bool {
    if path.is_dir() {
        std::fs::remove_dir(path).is_ok()
    } else {
        std::fs::remove_file(path).is_ok()
    }
}

/// `storage::ScopedFile`: a file that is deleted when this object is dropped,
/// unless it was released.
#[derive(Default)]
pub struct ScopedFile {
    path: PathBuf,
    /// Schedules file deletion.
    file_task_runner: Option<Arc<dyn TaskRunner>>,
    /// Runs in the reverse of the order they were added.
    scope_out_callbacks: Vec<ScopeOutCallback>,
}

impl ScopedFile {
    /// `ScopedFile(path, file_task_runner)`. `file_task_runner` is used to schedule
    /// file deletion.
    ///
    /// # Panics
    ///
    /// If `path` is not empty and `file_task_runner` is `None`. This is a `CHECK`
    /// in C++.
    pub fn new(path: PathBuf, file_task_runner: Option<Arc<dyn TaskRunner>>) -> Self {
        assert!(
            path.as_os_str().is_empty() || file_task_runner.is_some(),
            "path: {} needs a task runner",
            path.display()
        );
        Self {
            path,
            file_task_runner,
            scope_out_callbacks: Vec::new(),
        }
    }

    /// `AddScopeOutCallback`. The callback runs synchronously when the file is
    /// scoped out, before deletion is scheduled.
    pub fn add_scope_out_callback(&mut self, callback: ScopeOutCallback) {
        self.scope_out_callbacks.push(callback);
    }

    /// `path()`: the full file path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// `Release`: gives up the file. After this, the path is empty, and scoping out
    /// does not delete the file or run any callback. The callbacks are dropped.
    pub fn release(&mut self) -> PathBuf {
        let path = std::mem::take(&mut self.path);
        self.scope_out_callbacks.clear();
        path
    }

    /// `Reset`: runs the callbacks in reverse order, schedules the deletion of the
    /// file, and releases it. Does nothing if there is no file.
    pub fn reset(&mut self) {
        if self.path.as_os_str().is_empty() {
            return;
        }

        let callbacks = std::mem::take(&mut self.scope_out_callbacks);
        for callback in callbacks.into_iter().rev() {
            callback(&self.path);
        }

        if let Some(file_task_runner) = &self.file_task_runner {
            let path = self.path.clone();
            file_task_runner.post_task(Box::new(move || {
                delete_file(&path);
            }));
        }

        // Clear all fields.
        self.release();
    }

    /// `MoveFrom`: takes the file, the runner and the callbacks of `other`, and
    /// leaves `other` without a file. This object is reset first.
    pub fn move_from(&mut self, other: &mut ScopedFile) {
        self.reset();

        std::mem::swap(
            &mut self.scope_out_callbacks,
            &mut other.scope_out_callbacks,
        );
        self.file_task_runner = other.file_task_runner.clone();
        self.path = other.release();
    }
}

impl Drop for ScopedFile {
    /// `~ScopedFile`: resets the file.
    fn drop(&mut self) {
        self.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::Mutex;

    /// Keeps the tasks, to run them when the test says so. The tests use paths
    /// that do not exist, so deleting them does nothing.
    #[derive(Default)]
    struct FakeRunner {
        tasks: Mutex<Vec<Box<dyn FnOnce() + Send>>>,
    }

    impl TaskRunner for FakeRunner {
        fn post_task(&self, task: Box<dyn FnOnce() + Send>) {
            if let Ok(mut tasks) = self.tasks.lock() {
                tasks.push(task);
            }
        }
    }

    impl FakeRunner {
        fn pending(&self) -> usize {
            self.tasks.lock().map(|tasks| tasks.len()).unwrap_or(0)
        }

        fn run_all(&self) {
            let tasks = match self.tasks.lock() {
                Ok(mut tasks) => std::mem::take(&mut *tasks),
                Err(_) => Vec::new(),
            };
            for task in tasks {
                task();
            }
        }
    }

    fn missing_path(name: &str) -> PathBuf {
        PathBuf::from(format!("/sql-s1-no-such-dir/scoped-file-{name}"))
    }

    #[test]
    fn default_has_no_path() {
        let file = ScopedFile::default();
        assert!(file.path().as_os_str().is_empty());
    }

    #[test]
    #[should_panic(expected = "needs a task runner")]
    fn path_without_runner_panics() {
        let _ = ScopedFile::new(missing_path("no-runner"), None);
    }

    #[test]
    fn callbacks_run_in_reverse_order_then_deletion_is_scheduled() {
        let runner = Arc::new(FakeRunner::default());
        let path = missing_path("reverse");
        let order = Rc::new(RefCell::new(Vec::new()));
        {
            let mut file = ScopedFile::new(path.clone(), Some(runner.clone()));
            for name in ["first", "second"] {
                let order = Rc::clone(&order);
                file.add_scope_out_callback(Box::new(move |scoped_path: &Path| {
                    order.borrow_mut().push((name, scoped_path.to_path_buf()));
                }));
            }
            assert!(order.borrow().is_empty());
        }
        assert_eq!(
            order
                .borrow()
                .iter()
                .map(|(name, seen)| (*name, seen.clone()))
                .collect::<Vec<_>>(),
            [("second", path.clone()), ("first", path.clone())]
        );
        // The deletion waits for the runner.
        assert_eq!(runner.pending(), 1);
        runner.run_all();
        assert_eq!(runner.pending(), 0);
    }

    #[test]
    fn release_drops_callbacks_and_schedules_nothing() {
        let runner = Arc::new(FakeRunner::default());
        let path = missing_path("release");
        let ran = Rc::new(RefCell::new(false));
        let mut file = ScopedFile::new(path.clone(), Some(runner.clone()));
        let flag = Rc::clone(&ran);
        file.add_scope_out_callback(Box::new(move |_| *flag.borrow_mut() = true));
        assert_eq!(file.release(), path);
        assert!(file.path().as_os_str().is_empty());
        drop(file);
        assert!(!*ran.borrow());
        assert_eq!(runner.pending(), 0);
    }

    #[test]
    fn move_from_takes_the_file_and_resets_the_target() {
        let runner = Arc::new(FakeRunner::default());
        let first_path = missing_path("move-first");
        let second_path = missing_path("move-second");
        let mut target = ScopedFile::new(first_path, Some(runner.clone()));
        let mut source = ScopedFile::new(second_path.clone(), Some(runner.clone()));
        target.move_from(&mut source);
        assert!(source.path().as_os_str().is_empty());
        assert_eq!(target.path(), second_path.as_path());
        // The old file of the target was scheduled for deletion, once.
        assert_eq!(runner.pending(), 1);
        drop(target);
        assert_eq!(runner.pending(), 2);
    }

    #[test]
    fn reset_without_a_file_does_nothing() {
        let runner = Arc::new(FakeRunner::default());
        let mut file = ScopedFile::new(PathBuf::new(), Some(runner.clone()));
        file.reset();
        assert_eq!(runner.pending(), 0);
    }
}
