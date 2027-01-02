// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/common/task_util.h` and its `.cc`.
//!
//! The C++ templates take a variadic argument list. Here each composed
//! callback takes one argument, and several arguments are passed as a tuple.
//! A `TaskRunner` is the [`PostTaskRunner`] trait: `PostTask` of a task runner
//! that the caller supplies.

use std::rc::Rc;

/// A task that a task runner runs.
pub type PostedTask = Box<dyn FnOnce()>;

/// A once runner: the function that a once composed callback calls with the
/// task that runs the callback.
pub type OnceTaskRunner = Box<dyn FnOnce(PostedTask)>;

/// A repeating runner, as `OnceTaskRunner` but shared.
pub type RepeatingTaskRunner = Rc<dyn Fn(PostedTask)>;

/// The `PostTask` of a task runner. Returns false when the task was not
/// posted.
pub trait PostTaskRunner {
    /// Posts `task` to run later, in order with the other tasks of the runner.
    fn post_task(&self, task: PostedTask) -> bool;
}

/// `RunTaskWithTaskRunner`: posts `task` to `task_runner`.
pub fn run_task_with_task_runner(task_runner: &dyn PostTaskRunner, task: PostedTask) {
    let posted = task_runner.post_task(task);
    debug_assert!(posted);
}

/// `CreateComposedCallback` for a once callback. Calling the result passes the
/// argument to `runner`, which decides when `callback` runs.
pub fn create_composed_callback_once<A: 'static>(
    runner: OnceTaskRunner,
    callback: Box<dyn FnOnce(A)>,
) -> Box<dyn FnOnce(A)> {
    Box::new(move |args: A| runner(Box::new(move || callback(args))))
}

/// `CreateComposedCallback` for a repeating callback.
pub fn create_composed_callback_repeating<A: 'static>(
    runner: RepeatingTaskRunner,
    callback: Rc<dyn Fn(A)>,
) -> Rc<dyn Fn(A)> {
    Rc::new(move |args: A| {
        let callback = Rc::clone(&callback);
        runner(Box::new(move || callback(args)));
    })
}

/// `CreateRelayCallback` for a once callback: `callback` runs as a task of
/// `task_runner`, which is the task runner that was current when it was made.
pub fn create_relay_callback_once<A: 'static>(
    task_runner: Rc<dyn PostTaskRunner>,
    callback: Box<dyn FnOnce(A)>,
) -> Box<dyn FnOnce(A)> {
    let runner: OnceTaskRunner =
        Box::new(move |task| run_task_with_task_runner(task_runner.as_ref(), task));
    create_composed_callback_once(runner, callback)
}

/// `CreateRelayCallback` for a repeating callback.
pub fn create_relay_callback_repeating<A: 'static>(
    task_runner: Rc<dyn PostTaskRunner>,
    callback: Rc<dyn Fn(A)>,
) -> Rc<dyn Fn(A)> {
    let runner: RepeatingTaskRunner =
        Rc::new(move |task| run_task_with_task_runner(task_runner.as_ref(), task));
    create_composed_callback_repeating(runner, callback)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A task runner that keeps the tasks until `run_all` is called.
    #[derive(Default)]
    struct QueueRunner {
        tasks: RefCell<Vec<PostedTask>>,
    }

    impl QueueRunner {
        fn run_all(&self) {
            let tasks: Vec<_> = self.tasks.borrow_mut().drain(..).collect();
            for task in tasks {
                task();
            }
        }
    }

    impl PostTaskRunner for QueueRunner {
        fn post_task(&self, task: PostedTask) -> bool {
            self.tasks.borrow_mut().push(task);
            true
        }
    }

    #[test]
    fn relay_once_runs_the_callback_as_a_task() {
        let runner = Rc::new(QueueRunner::default());
        let seen = Rc::new(RefCell::new(Vec::new()));
        let seen_in_callback = Rc::clone(&seen);
        let relay = create_relay_callback_once::<i32>(
            Rc::clone(&runner) as Rc<dyn PostTaskRunner>,
            Box::new(move |value| seen_in_callback.borrow_mut().push(value)),
        );
        relay(7);
        assert!(seen.borrow().is_empty());
        runner.run_all();
        assert_eq!(vec![7], *seen.borrow());
    }

    #[test]
    fn relay_repeating_runs_the_callback_each_time() {
        let runner = Rc::new(QueueRunner::default());
        let count = Rc::new(RefCell::new(0));
        let count_in_callback = Rc::clone(&count);
        let relay = create_relay_callback_repeating::<()>(
            Rc::clone(&runner) as Rc<dyn PostTaskRunner>,
            Rc::new(move |()| *count_in_callback.borrow_mut() += 1),
        );
        relay(());
        relay(());
        runner.run_all();
        assert_eq!(2, *count.borrow());
    }

    #[test]
    fn composed_once_passes_the_argument_through_the_runner() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let seen_in_callback = Rc::clone(&seen);
        let composed = create_composed_callback_once::<&str>(
            Box::new(|task| task()),
            Box::new(move |value| seen_in_callback.borrow_mut().push(value)),
        );
        composed("x");
        assert_eq!(vec!["x"], *seen.borrow());
    }
}
