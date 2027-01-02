// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/visibility_timer/visibility_timer_tab_helper.h` and `.cc`: runs
//! tasks once a WebContents has been visible for a given time.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use content_public_s2::visibility::Visibility;
use content_public_s3::web_contents::WebContents;
use content_public_s3::web_contents_user_data::{
    create_for_web_contents, from_web_contents, WebContentsUserDataHost,
};

#[cfg(test)]
mod tests;

/// What this helper reads from the WebContents: `GetVisibility()` and
/// `IsBeingDestroyed()`. Every `WebContents` has them, through the blanket
/// implementation below. Tests give a small fake.
pub trait VisibilitySource {
    /// `GetVisibility()`.
    fn visibility(&self) -> Visibility;

    /// `IsBeingDestroyed()`.
    fn is_being_destroyed(&self) -> bool;
}

impl<T: WebContents + ?Sized> VisibilitySource for T {
    fn visibility(&self) -> Visibility {
        WebContents::get_visibility(self)
    }

    fn is_being_destroyed(&self) -> bool {
        WebContents::is_being_destroyed(self)
    }
}

/// `VisibilityTimerTabHelper::Task`: a task, and how long the contents must be
/// visible before it runs.
struct Task {
    visible_delay: TimeDelta,
    task: Box<dyn FnOnce()>,
}

/// The state that the timer callbacks share with the helper.
#[derive(Default)]
struct State {
    /// `task_queue_`: the front task is the one that is, or will be, timed.
    task_queue: VecDeque<Task>,
    /// The `timer_` member: the scheduled run of the front task, if any.
    timer: Option<TaskId>,
}

/// `visibility_timer::VisibilityTimerTabHelper`. At most one is attached to
/// each WebContents.
///
/// The C++ class is a `WebContentsObserver`. Here the embedder calls
/// [`VisibilityTimerTabHelper::on_visibility_changed`] in its place, since the
/// observer needs the whole observer machinery of the WebContents.
pub struct VisibilityTimerTabHelper<W: VisibilitySource + WebContentsUserDataHost + 'static> {
    web_contents: Weak<W>,
    queue: Rc<TaskQueue>,
    state: Rc<RefCell<State>>,
}

impl<W: VisibilitySource + WebContentsUserDataHost + 'static> VisibilityTimerTabHelper<W> {
    /// `VisibilityTimerTabHelper(WebContents*)`. The timers run on `queue`.
    fn new(web_contents: &Rc<W>, queue: Rc<TaskQueue>) -> Self {
        Self {
            web_contents: Rc::downgrade(web_contents),
            queue,
            state: Rc::default(),
        }
    }

    /// `VisibilityTimerTabHelper::CreateForWebContents()`: attaches a helper
    /// to `web_contents`, unless it has one.
    pub fn create_for_web_contents(web_contents: &Rc<W>, queue: Rc<TaskQueue>) {
        create_for_web_contents::<Self, W>(web_contents, |contents| {
            Self::new(contents, Rc::clone(&queue))
        });
    }

    /// `VisibilityTimerTabHelper::FromWebContents()`.
    pub fn from_web_contents(web_contents: &W) -> Option<Rc<Self>> {
        from_web_contents::<Self, W>(web_contents)
    }

    /// `PostTaskAfterVisibleDelay()`: runs `task` after the WebContents has
    /// been visible for a consecutive duration of at least `visible_delay`.
    ///
    /// The C++ `base::Location` is not kept: it only names the timer task
    /// for tracing, and the timer here has no such name.
    pub fn post_task_after_visible_delay(
        &self,
        task: impl FnOnce() + 'static,
        visible_delay: TimeDelta,
    ) {
        let Some(contents) = self.web_contents.upgrade() else {
            return;
        };
        if contents.is_being_destroyed() {
            return;
        }

        let start_timer = {
            let mut state = self.state.borrow_mut();
            state.task_queue.push_back(Task {
                visible_delay,
                task: Box::new(task),
            });
            contents.visibility() == Visibility::VISIBLE && state.task_queue.len() == 1
        };
        if start_timer {
            start_next_task_timer(&self.state, &self.queue, &self.web_contents);
        }
    }

    /// `OnVisibilityChanged()`: a visible WebContents starts the timer of the
    /// front task again, and a hidden one stops it.
    pub fn on_visibility_changed(&self, visibility: Visibility) {
        let has_tasks = !self.state.borrow().task_queue.is_empty();
        if !has_tasks {
            return;
        }
        if visibility == Visibility::VISIBLE {
            start_next_task_timer(&self.state, &self.queue, &self.web_contents);
        } else {
            stop_timer(&self.state, &self.queue);
        }
    }
}

/// `timer_.Stop()`: cancels the scheduled run, if there is one.
fn stop_timer(state: &Rc<RefCell<State>>, queue: &TaskQueue) {
    let timer = state.borrow_mut().timer.take();
    if let Some(id) = timer {
        queue.cancel(id);
    }
}

/// `StartNextTaskTimer()`: restarts the timer of the front task, with its
/// full delay.
fn start_next_task_timer<W: VisibilitySource + WebContentsUserDataHost + 'static>(
    state: &Rc<RefCell<State>>,
    queue: &Rc<TaskQueue>,
    web_contents: &Weak<W>,
) {
    stop_timer(state, queue);

    let guard = state.borrow_mut();
    let Some(front) = guard.task_queue.front() else {
        return;
    };
    let delay = front.visible_delay;
    drop(guard);

    // The callback holds weak references only. The queue owns the callback,
    // so a strong reference to the queue here would be a cycle. The helper
    // is cancelled when it is destroyed, so the callback must not keep it.
    let weak_state = Rc::downgrade(state);
    let weak_contents = web_contents.clone();
    let weak_queue = Rc::downgrade(queue);
    let id = queue.post_delayed(delay, move || {
        run_task(&weak_state, &weak_queue, &weak_contents);
    });
    state.borrow_mut().timer = Some(id);
}

/// `RunTask()`: runs the front task, which is now visible for long enough.
fn run_task<W: VisibilitySource + WebContentsUserDataHost + 'static>(
    weak_state: &Weak<RefCell<State>>,
    weak_queue: &Weak<TaskQueue>,
    web_contents: &Weak<W>,
) {
    let Some(state) = weak_state.upgrade() else {
        return;
    };
    let task = {
        let mut guard = state.borrow_mut();
        guard.timer = None;
        guard.task_queue.pop_front()
    };
    let Some(task) = task else {
        return;
    };
    debug_assert!(
        web_contents
            .upgrade()
            .is_none_or(|contents| contents.visibility() == Visibility::VISIBLE),
        "DCHECK_EQ(GetVisibility(), VISIBLE)"
    );

    let has_next = !state.borrow().task_queue.is_empty();
    if has_next {
        // The queue is running this callback, so it is alive.
        if let Some(queue) = weak_queue.upgrade() {
            start_next_task_timer(&state, &queue, web_contents);
        }
    }

    (task.task)();
}
