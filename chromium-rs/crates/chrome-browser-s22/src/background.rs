// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `base::ThreadPool::PostTaskAndReply` with `MayBlock()`, for the UI thread
//! of one task queue.
//!
//! The blocking part runs on a new background thread, and its result is
//! posted back to the queue through a [`RemotePoster`]. The reply is not
//! `Send` (it holds `Rc` and `Weak` values), so it is kept in a thread-local
//! table of the queue's thread, and the posted task only carries its number.

use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use chromium_base::task::TaskQueue;

thread_local! {
    /// The replies that wait for their background task, by reply number. Each
    /// entry is a `Box<Box<dyn FnOnce(R)>>` for the result type `R` of its task.
    static PENDING_REPLIES: RefCell<HashMap<u64, Box<dyn Any>>> =
        RefCell::new(HashMap::new());
}

/// The number of the next reply.
static NEXT_REPLY_ID: AtomicU64 = AtomicU64::new(0);

/// `PostTaskAndReply`: runs `task` on a background thread, then `reply` with
/// its result on `queue`. If the thread cannot be started, neither runs, and
/// the reply is dropped, as a pool that has shut down drops a task. A panic in
/// `task` ends the background thread and the reply does not run.
pub fn post_task_and_reply<R: Send + 'static>(
    queue: &TaskQueue,
    task: impl FnOnce() -> R + Send + 'static,
    reply: impl FnOnce(R) + 'static,
) {
    let id = NEXT_REPLY_ID.fetch_add(1, Ordering::Relaxed);
    let reply: Box<dyn FnOnce(R)> = Box::new(reply);
    PENDING_REPLIES.with(|pending| pending.borrow_mut().insert(id, Box::new(reply)));
    let poster = queue.remote_poster();
    let spawned = std::thread::Builder::new()
        .name("kiosk-background".to_owned())
        .spawn(move || {
            let result = task();
            poster.post(move || {
                let entry = PENDING_REPLIES.with(|pending| pending.borrow_mut().remove(&id));
                if let Some(entry) = entry {
                    if let Ok(reply) = entry.downcast::<Box<dyn FnOnce(R)>>() {
                        (*reply)(result);
                    }
                }
            });
        });
    if spawned.is_err() {
        PENDING_REPLIES.with(|pending| pending.borrow_mut().remove(&id));
    }
}

/// `base::ThreadPool::PostTask` with `MayBlock()`: runs `task` on a new
/// background thread, and nothing is sent back. A task that cannot start is
/// dropped.
pub fn post_task(task: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new()
        .name("kiosk-background".to_owned())
        .spawn(task);
}
