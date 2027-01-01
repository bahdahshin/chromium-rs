// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/browser/ash/policy/skyvault/waitable_scoped_temp_dir.{h,cc}`: a
//! temporary directory that is created in the background, and that callers
//! can wait for.
//!
//! The directory is created on a background thread, and the reply comes back
//! to the task queue of the caller. The callbacks stay on the calling
//! thread. Dropping the object removes the directory on a background thread,
//! or, if the directory is not created yet, as soon as it is.
//!
//! ## Differences from the C++
//! - `base::ScopedTempDir` is [`ScopedTempDir`]: a directory under
//!   `std::env::temp_dir()`, with a name made from the process id and a
//!   counter, removed when dropped.
//! - The `CHECK` that the directory can be created is an `assert!` on the
//!   reply, and the `CHECK` in `path` is an `assert!` too.
//! - The thread pool is the [`BackgroundRunner`] that the caller passes in.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering};

use chromium_base::task::TaskQueue;

/// A task for a background thread: `base::ThreadPool` with `MayBlock()`.
pub type BackgroundTask = Box<dyn FnOnce() + Send>;

/// Runs a task on a background thread. A runner that does not run a task drops it.
pub type BackgroundRunner = Rc<dyn Fn(BackgroundTask)>;

/// A runner that starts a thread for each task.
pub fn thread_runner() -> BackgroundRunner {
    Rc::new(|task| {
        // Without a thread the task is dropped, as after a shutdown.
        let _ = std::thread::Builder::new()
            .name("waitable-scoped-temp-dir".to_owned())
            .spawn(task);
    })
}

/// `base::ScopedTempDir`: a directory that is removed when dropped.
#[derive(Debug)]
pub struct ScopedTempDir {
    path: PathBuf,
}

/// The counter of the names of the directories of this process.
static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

impl ScopedTempDir {
    /// `CreateUniqueTempDir`: a new, empty directory under the temporary
    /// directory of the system.
    fn create_unique() -> io::Result<Self> {
        let base = std::env::temp_dir();
        let mut last_error = None;
        for _ in 0..100 {
            let name = format!(
                "scoped_dir{}_{}",
                std::process::id(),
                NEXT_DIR.fetch_add(1, Ordering::Relaxed)
            );
            match fs::create_dir(base.join(&name)) {
                Ok(()) => {
                    return Ok(Self {
                        path: base.join(name),
                    })
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    last_error = Some(error);
                }
                Err(error) => return Err(error),
            }
        }
        Err(last_error.unwrap_or_else(|| io::Error::other("no unique name")))
    }

    /// `GetPath()`.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for ScopedTempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// The state of one `WaitableScopedTempDir`, kept on the calling thread.
#[derive(Default)]
struct State {
    /// The directory, once it is created.
    temp_dir: Option<ScopedTempDir>,
    /// Whether the directory is created: `created_`.
    created: bool,
    /// The callbacks that wait for the directory: `on_path_ready_callbacks_`.
    on_path_ready_callbacks: VecDeque<Box<dyn FnOnce()>>,
}

thread_local! {
    /// The objects of this thread that wait for their directory. The reply
    /// task holds only the number of its object, as the C++ reply holds a
    /// `WeakPtr`.
    static PENDING: RefCell<HashMap<u64, Weak<RefCell<State>>>> =
        RefCell::new(HashMap::new());
}

/// The number of the next object.
static NEXT_OBJECT: AtomicU64 = AtomicU64::new(0);

/// `WaitableScopedTempDir`.
pub struct WaitableScopedTempDir {
    id: u64,
    state: Rc<RefCell<State>>,
    run: BackgroundRunner,
}

impl WaitableScopedTempDir {
    /// `WaitableScopedTempDir()`: starts creating the directory on a
    /// background thread, and replies to `queue`.
    pub fn new(queue: &TaskQueue, run: &BackgroundRunner) -> Self {
        let id = NEXT_OBJECT.fetch_add(1, Ordering::Relaxed);
        let state = Rc::new(RefCell::new(State::default()));
        PENDING.with(|pending| {
            pending.borrow_mut().insert(id, Rc::downgrade(&state));
        });

        let poster = queue.remote_poster();
        run(Box::new(move || {
            let result = ScopedTempDir::create_unique();
            poster.post(move || deliver_temp_dir(id, result));
        }));

        Self {
            id,
            state,
            run: Rc::clone(run),
        }
    }

    /// `WaitForPath(callback)`: runs `callback` now if the directory exists,
    /// else once it is created.
    pub fn wait_for_path(&self, callback: Box<dyn FnOnce()>) {
        let run_now = {
            let mut state = self.state.borrow_mut();
            if state.created {
                Some(callback)
            } else {
                state.on_path_ready_callbacks.push_back(callback);
                None
            }
        };
        // The borrow ends before the callback runs.
        if let Some(callback) = run_now {
            callback();
        }
    }

    /// `path()`: the path of the directory.
    ///
    /// # Panics
    ///
    /// Panics if the directory is not created yet, as the C++ `CHECK` does.
    pub fn path(&self) -> PathBuf {
        let state = self.state.borrow();
        assert!(state.created, "the temporary directory is not created yet");
        state
            .temp_dir
            .as_ref()
            .map(|dir| dir.path().to_path_buf())
            .unwrap_or_default()
    }
}

/// `OnTempDirCreated`: the reply of the background thread, on the calling
/// thread. Without an object the directory is dropped here.
fn deliver_temp_dir(id: u64, result: io::Result<ScopedTempDir>) {
    let state = PENDING.with(|pending| pending.borrow_mut().remove(&id));
    let Some(state) = state.and_then(|weak| weak.upgrade()) else {
        // The object is gone: the directory is removed with `result`.
        return;
    };
    let temp_dir = result.unwrap_or_else(|error| {
        panic!("the temporary directory cannot be created: {error}");
    });

    let callbacks = {
        let mut state = state.borrow_mut();
        state.temp_dir = Some(temp_dir);
        state.created = true;
        std::mem::take(&mut state.on_path_ready_callbacks)
    };
    // The callbacks run without a borrow, in the order they were added.
    for callback in callbacks {
        callback();
    }
}

impl Drop for WaitableScopedTempDir {
    /// Removes the directory on a background thread, and stops the reply.
    fn drop(&mut self) {
        PENDING.with(|pending| {
            pending.borrow_mut().remove(&self.id);
        });
        let temp_dir = self.state.borrow_mut().temp_dir.take();
        if let Some(temp_dir) = temp_dir {
            (self.run)(Box::new(move || drop(temp_dir)));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    /// A runner that runs each task at once, on this thread.
    fn inline_runner() -> BackgroundRunner {
        Rc::new(|task| task())
    }

    #[test]
    fn callback_waits_for_the_directory() {
        let queue = TaskQueue::default();
        let run = inline_runner();
        let dir = WaitableScopedTempDir::new(&queue, &run);
        let called = Rc::new(Cell::new(false));
        let flag = Rc::clone(&called);
        dir.wait_for_path(Box::new(move || flag.set(true)));
        assert!(!called.get());

        queue.run_until_idle();
        assert!(called.get());
        assert!(dir.path().is_dir());
    }

    #[test]
    fn callback_runs_at_once_after_creation() {
        let queue = TaskQueue::default();
        let run = inline_runner();
        let dir = WaitableScopedTempDir::new(&queue, &run);
        queue.run_until_idle();

        let called = Rc::new(Cell::new(false));
        let flag = Rc::clone(&called);
        dir.wait_for_path(Box::new(move || flag.set(true)));
        assert!(called.get());
    }

    #[test]
    fn callbacks_run_in_order() {
        let queue = TaskQueue::default();
        let run = inline_runner();
        let dir = WaitableScopedTempDir::new(&queue, &run);
        let order = Rc::new(RefCell::new(Vec::new()));
        for i in 0..3 {
            let order = Rc::clone(&order);
            dir.wait_for_path(Box::new(move || order.borrow_mut().push(i)));
        }
        queue.run_until_idle();
        assert_eq!(*order.borrow(), vec![0, 1, 2]);
    }

    #[test]
    fn dropping_removes_the_directory() {
        let queue = TaskQueue::default();
        let run = inline_runner();
        let dir = WaitableScopedTempDir::new(&queue, &run);
        queue.run_until_idle();
        let path = dir.path();
        assert!(path.is_dir());
        drop(dir);
        assert!(!path.exists());
    }
}
