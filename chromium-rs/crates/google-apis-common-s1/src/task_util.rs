// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/common/task_util.{h,cc}`.
//!
//! A relay callback runs its callback as a task on a task queue, so that the
//! callback runs later, in the order of that queue, even when it is called
//! from another place. The C++ variadic templates become generic functions
//! over one argument tuple: `Args` is `()` for no argument, `(A,)` for one, and
//! so on.

use crate::api_error_codes::ApiErrorCode;
use crate::base_requests::GetContentCallback;
use chromium_base::task::TaskQueue;
use std::rc::Rc;

/// `RunTaskWithTaskRunner`: posts `task` to `task_runner`.
pub fn run_task_with_task_runner(task_runner: &TaskQueue, task: impl FnOnce() + 'static) {
    // C++ checks that the post succeeded. A task queue accepts every task.
    let _ = task_runner.post(task);
}

/// A task that runs once.
pub type Task = Box<dyn FnOnce()>;

/// `CreateComposedCallback` for a repeating callback: calls `runner` with a
/// task that calls `callback` with the arguments.
pub fn create_composed_callback<Args: 'static>(
    runner: Rc<dyn Fn(Task)>,
    callback: Rc<dyn Fn(Args)>,
) -> Rc<dyn Fn(Args)> {
    Rc::new(move |args: Args| {
        let callback = callback.clone();
        runner(Box::new(move || callback(args)));
    })
}

/// `CreateComposedCallback` for a one-shot callback.
pub fn create_composed_callback_once<Args: 'static>(
    runner: Box<dyn FnOnce(Task)>,
    callback: Box<dyn FnOnce(Args)>,
) -> Box<dyn FnOnce(Args)> {
    Box::new(move |args: Args| {
        runner(Box::new(move || callback(args)));
    })
}

/// `CreateRelayCallback` for a one-shot callback: the callback runs as a task
/// on `task_runner`.
pub fn create_relay_callback_once<Args: 'static>(
    task_runner: TaskQueue,
    callback: Box<dyn FnOnce(Args)>,
) -> Box<dyn FnOnce(Args)> {
    create_composed_callback_once(
        Box::new(move |task: Box<dyn FnOnce()>| run_task_with_task_runner(&task_runner, task)),
        callback,
    )
}

/// `CreateRelayCallback` for the repeating get-content callback.
pub fn create_relay_callback(
    task_runner: TaskQueue,
    callback: GetContentCallback,
) -> GetContentCallback {
    let composed = create_composed_callback(
        Rc::new(move |task: Box<dyn FnOnce()>| run_task_with_task_runner(&task_runner, task)),
        Rc::new(
            move |(code, body, first_chunk): (ApiErrorCode, Vec<u8>, bool)| {
                callback(code, body, first_chunk)
            },
        ),
    );
    Rc::new(move |code, body, first_chunk| composed((code, body, first_chunk)))
}
