// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/sync_file_system/drive_backend/callback_helper.h`.
//!
//! A relayed callback runs on the queue of a [`RemotePoster`], instead of on the
//! thread that calls it. Calling the relayed callback posts the call. If the
//! relayed callback is dropped before it is called, the callback itself is
//! dropped on the queue, as the C++ holder posts `DeleteCallback`.
//!
//! The C++ variadic `Args...` are one argument here. Pass a tuple for several.
//! The C++ `RunsTasksInCurrentSequence` check is not ported: a
//! [`RemotePoster`] cannot tell whether its queue runs on the current thread.

use std::marker::PhantomData;
use std::sync::Arc;

use chromium_base::task::{RemotePoster, TaskQueue};

/// Holds a one-shot callback and posts its call to a queue.
pub struct OnceHolder<A, F: Send + 'static> {
    poster: RemotePoster,
    /// `None` after the call was posted, so that the drop does not post again.
    callback: Option<F>,
    marker: PhantomData<fn(A)>,
}

impl<A, F: Send + 'static> OnceHolder<A, F> {
    /// `CallbackHolder(task_runner, from_here, callback)`.
    fn new(poster: RemotePoster, callback: F) -> Self {
        Self {
            poster,
            callback: Some(callback),
            marker: PhantomData,
        }
    }
}

impl<A: Send + 'static, F: FnOnce(A) + Send + 'static> OnceHolder<A, F> {
    /// `CallbackHolder::Run`: posts the call of the callback with `arg`.
    fn run(mut self, arg: A) {
        if let Some(callback) = self.callback.take() {
            self.poster.post(move || callback(arg));
        }
    }
}

impl<A, F: Send + 'static> Drop for OnceHolder<A, F> {
    /// Posts the drop of a callback that was never called, so that it is
    /// destroyed on the queue.
    fn drop(&mut self) {
        if let Some(callback) = self.callback.take() {
            self.poster.post(move || delete_callback(callback));
        }
    }
}

/// `CallbackHolder::DeleteCallback`: destroys the callback. It is posted, so that
/// the callback is destroyed on the queue.
fn delete_callback<T>(callback: T) {
    drop(callback);
}

/// Holds a repeatable callback and posts each call to a queue.
pub struct RepeatingHolder<A, F: Send + Sync + 'static> {
    poster: RemotePoster,
    /// `None` only when there is no callback.
    callback: Option<Arc<F>>,
    marker: PhantomData<fn(A)>,
}

impl<A, F: Send + Sync + 'static> RepeatingHolder<A, F> {
    /// `CallbackHolder(task_runner, from_here, callback)` for a repeating callback.
    fn new(poster: RemotePoster, callback: F) -> Self {
        Self {
            poster,
            callback: Some(Arc::new(callback)),
            marker: PhantomData,
        }
    }
}

impl<A: Send + 'static, F: Fn(A) + Send + Sync + 'static> RepeatingHolder<A, F> {
    /// `MakeClosure` for a repeating callback: posts a call of the callback with
    /// `arg`.
    fn run(&self, arg: A) {
        if let Some(callback) = &self.callback {
            let callback = Arc::clone(callback);
            self.poster.post(move || callback(arg));
        }
    }
}

impl<A, F: Send + Sync + 'static> Drop for RepeatingHolder<A, F> {
    /// Posts the drop of the callback, so that it is destroyed on the queue.
    fn drop(&mut self) {
        if let Some(callback) = self.callback.take() {
            self.poster.post(move || delete_callback(callback));
        }
    }
}

/// `RelayCallbackToTaskRunner` for a one-shot callback. Returns `None` for a
/// null callback. The returned callback posts the call of `callback` to
/// `poster`.
pub fn relay_callback_to_task_runner<A, F>(
    poster: &RemotePoster,
    callback: Option<F>,
) -> Option<impl FnOnce(A) + Send + 'static>
where
    A: Send + 'static,
    F: FnOnce(A) + Send + 'static,
{
    let callback = callback?;
    let holder: OnceHolder<A, F> = OnceHolder::new(poster.clone(), callback);
    Some(move |arg: A| holder.run(arg))
}

/// `RelayCallbackToTaskRunner` for a repeating callback. Returns `None` for a
/// null callback.
pub fn relay_repeating_callback_to_task_runner<A, F>(
    poster: &RemotePoster,
    callback: Option<F>,
) -> Option<impl Fn(A) + Send + Sync + 'static>
where
    A: Send + 'static,
    F: Fn(A) + Send + Sync + 'static,
{
    let callback = callback?;
    let holder: RepeatingHolder<A, F> = RepeatingHolder::new(poster.clone(), callback);
    Some(move |arg: A| holder.run(arg))
}

/// `RelayCallbackToCurrentThread` for a one-shot callback: relays to `queue`,
/// which runs on the current thread.
pub fn relay_callback_to_current_thread<A, F>(
    queue: &TaskQueue,
    callback: Option<F>,
) -> Option<impl FnOnce(A) + Send + 'static>
where
    A: Send + 'static,
    F: FnOnce(A) + Send + 'static,
{
    relay_callback_to_task_runner(&queue.remote_poster(), callback)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    #[test]
    fn basic_test() {
        let queue = TaskQueue::default();
        let poster = queue.remote_poster();
        let called = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&called);
        let relayed = relay_callback_to_task_runner(
            &poster,
            Some(move |_: i32| {
                assert!(!flag.load(Ordering::SeqCst));
                flag.store(true, Ordering::SeqCst);
            }),
        );
        let Some(relayed) = relayed else {
            panic!("callback was not relayed");
        };
        relayed(0);
        assert!(!called.load(Ordering::SeqCst));
        queue.run_until_idle();
        assert!(called.load(Ordering::SeqCst));

        let called = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&called);
        let relayed = relay_callback_to_task_runner(
            &poster,
            Some(move |_: Box<i32>| {
                flag.store(true, Ordering::SeqCst);
            }),
        );
        let Some(relayed) = relayed else {
            panic!("callback was not relayed");
        };
        relayed(Box::new(0));
        assert!(!called.load(Ordering::SeqCst));
        queue.run_until_idle();
        assert!(called.load(Ordering::SeqCst));
    }

    #[test]
    fn run_on_other_thread_test() {
        let queue = TaskQueue::default();
        let poster = queue.remote_poster();
        let ui_thread = std::thread::current().id();
        let verified_on_ui = Arc::new(AtomicBool::new(false));
        let quit = Arc::new(AtomicBool::new(false));
        let worker_poster = poster.clone();
        let verified = Arc::clone(&verified_on_ui);
        let quit_flag = Arc::clone(&quit);
        let worker = std::thread::spawn(move || {
            let check = relay_callback_to_task_runner(
                &worker_poster,
                Some(move |()| {
                    verified.store(std::thread::current().id() == ui_thread, Ordering::SeqCst);
                }),
            );
            if let Some(check) = check {
                check(());
            }
            let quit_closure = relay_callback_to_task_runner(
                &worker_poster,
                Some(move |()| quit_flag.store(true, Ordering::SeqCst)),
            );
            if let Some(quit_closure) = quit_closure {
                quit_closure(());
            }
        });
        while !quit.load(Ordering::SeqCst) {
            assert!(queue.run_until_remote_task(Duration::from_secs(10)));
        }
        assert!(verified_on_ui.load(Ordering::SeqCst));
        assert!(worker.join().is_ok());
    }

    #[test]
    fn pass_null_function_test() {
        let queue = TaskQueue::default();
        let relayed = relay_callback_to_current_thread::<(), fn(())>(&queue, None);
        assert!(relayed.is_none());
        let repeating =
            relay_repeating_callback_to_task_runner::<(), fn(())>(&queue.remote_poster(), None);
        assert!(repeating.is_none());
    }

    #[test]
    fn unrun_callback_is_released_on_the_queue() {
        let queue = TaskQueue::default();
        let owned = Arc::new(());
        let captured = Arc::clone(&owned);
        let relayed = relay_callback_to_current_thread(
            &queue,
            Some(move |(): ()| {
                drop(captured);
            }),
        );
        assert_eq!(2, Arc::strong_count(&owned));
        drop(relayed);
        // The drop is posted, so the callback is released by the queue.
        assert_eq!(2, Arc::strong_count(&owned));
        queue.run_until_idle();
        assert_eq!(1, Arc::strong_count(&owned));
    }

    #[test]
    fn repeating_callback_runs_each_time() {
        let queue = TaskQueue::default();
        let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = Arc::clone(&count);
        let relayed = relay_repeating_callback_to_task_runner(
            &queue.remote_poster(),
            Some(move |n: usize| {
                counter.fetch_add(n, Ordering::SeqCst);
            }),
        );
        let Some(relayed) = relayed else {
            panic!("callback was not relayed");
        };
        relayed(1);
        relayed(2);
        assert_eq!(0, count.load(Ordering::SeqCst));
        queue.run_until_idle();
        assert_eq!(3, count.load(Ordering::SeqCst));
    }
}
