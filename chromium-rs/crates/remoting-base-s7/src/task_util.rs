// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/task_util.h`.
//!
//! [`wrap_callback_to_current_sequence`] wraps a callback so that it runs on the
//! queue where the wrapper was made. [`post_with_callback`] calls a method of an
//! object that lives on another queue, and gives the method a callback that
//! comes back to the caller's queue.
//!
//! Differences from the C++:
//!
//! - The current sequence is the [`TaskQueue`] that the caller passes, since
//!   `SequencedTaskRunner::GetCurrentDefault()` has no counterpart here. The
//!   test "runs in the current sequence" is the test "runs on the thread that
//!   made the wrapper", which holds for one queue per thread.
//! - The callback must be `Send`, since it may be called from another thread
//!   and then moved to the queue. The C++ `OnceCallback` has no such bound.
//! - The arguments of a callback are one tuple, since Rust has no variadic
//!   templates. A callback with no arguments takes `()`.
//! - `base::SequenceBound` is not in the workspace. [`SequenceBoundClient`] is
//!   the one call of it that these functions make, `AsyncCall`, and the caller
//!   supplies the implementation.
//! - The `base::Location` argument is not kept, since it has no behaviour here.

use std::thread::{self, ThreadId};

use chromium_base::task::{RemotePoster, TaskQueue};

/// Wraps `callback` so that it runs on the queue `queue`. The wrapper runs the
/// callback at once when it is called on the thread that made the wrapper, and
/// otherwise posts it to `queue`. `WrapCallbackToCurrentSequence` in C++.
///
/// If the queue is gone when the wrapper is called from another thread, the
/// callback is dropped, as a `PostTask` to a dead task runner does.
pub fn wrap_callback_to_current_sequence<Args>(
    queue: &TaskQueue,
    callback: impl FnOnce(Args) + Send + 'static,
) -> impl FnOnce(Args) + Send + 'static
where
    Args: Send + 'static,
{
    let poster: RemotePoster = queue.remote_poster();
    let origin: ThreadId = thread::current().id();
    move |args: Args| {
        if thread::current().id() == origin {
            callback(args);
            return;
        }
        poster.post(move || callback(args));
    }
}

/// The one call of `base::SequenceBound` that [`post_with_callback`] makes:
/// `AsyncCall`. It runs `task` with the object, on the object's own queue.
pub trait SequenceBoundClient<T> {
    /// Runs `task` on the sequence that owns the object.
    fn async_call(&self, task: Box<dyn FnOnce(&mut T) + Send>);
}

/// Calls `method` on the object of `client`, and passes it `args` and a
/// callback as the last argument. The callback runs on the queue `queue`, which
/// is the current sequence of the caller. `PostWithCallback` in C++.
pub fn post_with_callback<T, Args, CallbackArgs>(
    queue: &TaskQueue,
    client: &impl SequenceBoundClient<T>,
    method: impl FnOnce(&mut T, Args, Box<dyn FnOnce(CallbackArgs) + Send>) + Send + 'static,
    callback: impl FnOnce(CallbackArgs) + Send + 'static,
    args: Args,
) where
    Args: Send + 'static,
    CallbackArgs: Send + 'static,
{
    let wrapped = wrap_callback_to_current_sequence(queue, callback);
    client.async_call(Box::new(move |object: &mut T| {
        method(object, args, Box::new(wrapped));
    }));
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use super::*;

    #[test]
    fn callback_runs_at_once_on_the_same_thread() {
        let queue = TaskQueue::default();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        let wrapped = wrap_callback_to_current_sequence(&queue, move |value: i32| {
            sink.lock().unwrap_or_else(|e| e.into_inner()).push(value);
        });
        wrapped(7);
        assert_eq!(*seen.lock().unwrap_or_else(|e| e.into_inner()), vec![7]);
    }

    #[test]
    fn callback_is_posted_when_called_from_another_thread() {
        let queue = TaskQueue::default();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        let wrapped = wrap_callback_to_current_sequence(&queue, move |value: i32| {
            sink.lock().unwrap_or_else(|e| e.into_inner()).push(value);
        });
        thread::spawn(move || wrapped(9)).join().ok();
        assert!(seen.lock().unwrap_or_else(|e| e.into_inner()).is_empty());
        assert!(queue.run_until_remote_task(Duration::from_secs(10)));
        assert_eq!(*seen.lock().unwrap_or_else(|e| e.into_inner()), vec![9]);
    }

    /// Runs each task on a new thread, which owns the object.
    struct ThreadClient {
        sender: Mutex<mpsc::Sender<std::thread::JoinHandle<()>>>,
    }

    impl SequenceBoundClient<Vec<i32>> for ThreadClient {
        fn async_call(&self, task: Box<dyn FnOnce(&mut Vec<i32>) + Send>) {
            let handle = thread::spawn(move || {
                let mut object = vec![1, 2];
                task(&mut object);
            });
            if let Ok(sender) = self.sender.lock() {
                sender.send(handle).ok();
            }
        }
    }

    #[test]
    fn post_with_callback_calls_method_and_comes_back() {
        let queue = TaskQueue::default();
        let (sender, receiver) = mpsc::channel();
        let client = ThreadClient {
            sender: Mutex::new(sender),
        };
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        post_with_callback(
            &queue,
            &client,
            |object: &mut Vec<i32>, arg: i32, done: Box<dyn FnOnce(i32) + Send>| {
                object.push(arg);
                done(object.iter().sum());
            },
            move |sum: i32| {
                sink.lock().unwrap_or_else(|e| e.into_inner()).push(sum);
            },
            10,
        );
        if let Ok(handle) = receiver.recv_timeout(Duration::from_secs(10)) {
            handle.join().ok();
        }
        assert!(queue.run_until_remote_task(Duration::from_secs(10)));
        assert_eq!(*seen.lock().unwrap_or_else(|e| e.into_inner()), vec![13]);
    }
}
