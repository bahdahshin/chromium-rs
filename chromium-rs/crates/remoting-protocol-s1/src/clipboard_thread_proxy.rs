// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/clipboard_thread_proxy.{h,cc}`.
//!
//! The C++ proxy posts the event to a sequenced task runner when the caller is
//! on another sequence. The stub is a `Weak` pointer that is not `Send`, so
//! this port runs the event on the caller's thread only when the runner says
//! so. [`SequencedTaskRunner`] stands in for `base::SequencedTaskRunner`.

use std::cell::RefCell;
use std::rc::Weak;

use chromium_proto::remoting::proto::event::ClipboardEvent;
use remoting_base_s2::protocol::clipboard_stub::ClipboardStub;

/// The task runner that the proxy posts to.
pub trait SequencedTaskRunner {
    /// Whether the caller is on the sequence of this runner.
    fn runs_tasks_in_current_sequence(&self) -> bool;

    /// Posts `task` to run on the sequence of this runner.
    fn post_task(&self, task: Box<dyn FnOnce()>);
}

/// Injects events into a clipboard stub on the sequence of its task runner.
pub struct ClipboardThreadProxy<R: SequencedTaskRunner> {
    clipboard_stub: Option<Weak<RefCell<dyn ClipboardStub>>>,
    clipboard_stub_task_runner: R,
}

impl<R: SequencedTaskRunner> ClipboardThreadProxy<R> {
    /// Creates a proxy for `clipboard_stub`, which runs on
    /// `clipboard_stub_task_runner`.
    pub fn new(
        clipboard_stub: Option<Weak<RefCell<dyn ClipboardStub>>>,
        clipboard_stub_task_runner: R,
    ) -> Self {
        Self {
            clipboard_stub,
            clipboard_stub_task_runner,
        }
    }

    /// Injects `event` into the stub, now or when the task runs.
    pub fn inject_clipboard_event(&self, event: &ClipboardEvent) {
        if self
            .clipboard_stub_task_runner
            .runs_tasks_in_current_sequence()
        {
            inject_clipboard_event_static(self.clipboard_stub.as_ref(), event);
            return;
        }
        let clipboard_stub = self.clipboard_stub.clone();
        let event = event.clone();
        self.clipboard_stub_task_runner.post_task(Box::new(move || {
            inject_clipboard_event_static(clipboard_stub.as_ref(), &event);
        }));
    }
}

impl<R: SequencedTaskRunner> ClipboardStub for ClipboardThreadProxy<R> {
    fn inject_clipboard_event(&mut self, event: &ClipboardEvent) {
        ClipboardThreadProxy::inject_clipboard_event(self, event);
    }
}

/// Injects `event` into the stub, if the weak pointer to the stub is valid.
fn inject_clipboard_event_static(
    clipboard_stub: Option<&Weak<RefCell<dyn ClipboardStub>>>,
    event: &ClipboardEvent,
) {
    if let Some(stub) = clipboard_stub.and_then(Weak::upgrade) {
        stub.borrow_mut().inject_clipboard_event(event);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::rc::Rc;

    use super::*;

    /// A task runner that queues the tasks, and says whether the caller is on its
    /// sequence.
    type TaskQueue = Rc<RefCell<VecDeque<Box<dyn FnOnce()>>>>;

    #[derive(Clone)]
    struct FakeTaskRunner {
        on_current_sequence: bool,
        queue: TaskQueue,
    }

    impl SequencedTaskRunner for FakeTaskRunner {
        fn runs_tasks_in_current_sequence(&self) -> bool {
            self.on_current_sequence
        }

        fn post_task(&self, task: Box<dyn FnOnce()>) {
            self.queue.borrow_mut().push_back(task);
        }
    }

    impl FakeTaskRunner {
        fn new(on_current_sequence: bool) -> Self {
            Self {
                on_current_sequence,
                queue: Rc::new(RefCell::new(VecDeque::new())),
            }
        }

        /// Runs the queued tasks, in order.
        fn run_all(&self) {
            loop {
                let task = self.queue.borrow_mut().pop_front();
                match task {
                    Some(task) => task(),
                    None => break,
                }
            }
        }
    }

    #[derive(Default)]
    struct MockClipboardStub {
        received: Vec<ClipboardEvent>,
    }

    impl ClipboardStub for MockClipboardStub {
        fn inject_clipboard_event(&mut self, event: &ClipboardEvent) {
            self.received.push(event.clone());
        }
    }

    fn make_clipboard_event(mime_type: &str, data: &str) -> ClipboardEvent {
        ClipboardEvent {
            mime_type: Some(mime_type.to_string()),
            data: Some(data.as_bytes().to_vec()),
            ..ClipboardEvent::default()
        }
    }

    #[test]
    fn injects_directly_on_same_sequence() {
        let stub = Rc::new(RefCell::new(MockClipboardStub::default()));
        let stub_dyn: Rc<RefCell<dyn ClipboardStub>> = stub.clone();
        let runner = FakeTaskRunner::new(true);
        let proxy = ClipboardThreadProxy::new(Some(Rc::downgrade(&stub_dyn)), runner.clone());
        proxy.inject_clipboard_event(&make_clipboard_event("text", "foo"));
        // The event is delivered synchronously.
        assert_eq!(
            stub.borrow().received,
            vec![make_clipboard_event("text", "foo")]
        );
        assert!(runner.queue.borrow().is_empty());
    }

    #[test]
    fn posts_from_other_sequence() {
        let stub = Rc::new(RefCell::new(MockClipboardStub::default()));
        let stub_dyn: Rc<RefCell<dyn ClipboardStub>> = stub.clone();
        let runner = FakeTaskRunner::new(false);
        let proxy = ClipboardThreadProxy::new(Some(Rc::downgrade(&stub_dyn)), runner.clone());
        proxy.inject_clipboard_event(&make_clipboard_event("text", "foo"));
        assert!(stub.borrow().received.is_empty());
        runner.run_all();
        assert_eq!(
            stub.borrow().received,
            vec![make_clipboard_event("text", "foo")]
        );
    }

    /// Counts the events it receives.
    struct CountingClipboardStub {
        count: Rc<Cell<usize>>,
    }

    impl ClipboardStub for CountingClipboardStub {
        fn inject_clipboard_event(&mut self, _event: &ClipboardEvent) {
            self.count.set(self.count.get() + 1);
        }
    }

    #[test]
    fn drops_posted_event_after_stub_invalidated() {
        let count = Rc::new(Cell::new(0));
        let stub: Rc<RefCell<dyn ClipboardStub>> = Rc::new(RefCell::new(CountingClipboardStub {
            count: Rc::clone(&count),
        }));
        let runner = FakeTaskRunner::new(false);
        let proxy = ClipboardThreadProxy::new(Some(Rc::downgrade(&stub)), runner.clone());
        proxy.inject_clipboard_event(&make_clipboard_event("text", "foo"));
        // The stub is destroyed before the posted task runs, so the event is
        // dropped and the stub receives nothing.
        drop(stub);
        runner.run_all();
        assert_eq!(count.get(), 0);
    }
}
