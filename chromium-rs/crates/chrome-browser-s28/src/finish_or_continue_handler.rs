// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/intro/finish_or_continue_handler.h` and `.cc`.
//!
//! The mojom interface `intro::mojom::FinishOrContinuePageHandler` is generated
//! from `finish_or_continue.mojom`, which no crate has. Its two methods are the
//! trait [`FinishOrContinuePageHandler`], and the pipe is a
//! [`PendingReceiver`] of that trait.
//!
//! The receiver does not own the handler: it is bound to a small target that
//! holds a `Weak` of it, so that the handler and its receiver do not form a
//! cycle.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingReceiver, Receiver};

/// `FinishOrContinueHandler::FinishOrContinueCallback`.
pub type FinishOrContinueCallback = Box<dyn FnOnce(FinishOrContinueChoice)>;

/// `FinishOrContinueChoice`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FinishOrContinueChoice {
    StartBrowsing,
    ContinueEducation,
}

/// `intro::mojom::FinishOrContinuePageHandler`.
pub trait FinishOrContinuePageHandler {
    /// Called when the user clicks the "Start browsing" button.
    fn start_browsing(&self);
    /// Called when the user clicks "See more tips" or "What's new".
    fn continue_education(&self);
}

/// `FinishOrContinueHandler`.
pub struct FinishOrContinueHandler {
    /// `callback_`: taken out when it runs, so it runs once.
    callback: RefCell<Option<FinishOrContinueCallback>>,
    /// `receiver_`: the bound pipe. Kept so that the binding lasts as long as the
    /// handler.
    receiver: RefCell<Option<Receiver<dyn FinishOrContinuePageHandler>>>,
}

/// The target that the receiver calls, which holds only a `Weak` handler.
struct ReceiverTarget(Weak<FinishOrContinueHandler>);

impl FinishOrContinuePageHandler for ReceiverTarget {
    fn start_browsing(&self) {
        if let Some(handler) = self.0.upgrade() {
            handler.handle_choice(FinishOrContinueChoice::StartBrowsing);
        }
    }

    fn continue_education(&self) {
        if let Some(handler) = self.0.upgrade() {
            handler.handle_choice(FinishOrContinueChoice::ContinueEducation);
        }
    }
}

impl FinishOrContinueHandler {
    /// `FinishOrContinueHandler(callback, receiver)`: binds `receiver` to the
    /// handler.
    ///
    /// # Panics
    ///
    /// Panics if `callback` is `None`, as the C++ `CHECK` does.
    pub fn new(
        callback: Option<FinishOrContinueCallback>,
        receiver: PendingReceiver<dyn FinishOrContinuePageHandler>,
    ) -> Rc<Self> {
        assert!(callback.is_some(), "FinishOrContinueHandler: null callback");
        let handler = Rc::new(Self {
            callback: RefCell::new(callback),
            receiver: RefCell::new(None),
        });
        let target: Rc<dyn FinishOrContinuePageHandler> =
            Rc::new(ReceiverTarget(Rc::downgrade(&handler)));
        *handler.receiver.borrow_mut() = Some(receiver.bind(target));
        handler
    }

    /// `HandleChoice()`: runs the callback with `choice`, if it has not run.
    fn handle_choice(&self, choice: FinishOrContinueChoice) {
        // Taken out first, so that the callback may call back into the handler.
        let callback = self.callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(choice);
        }
    }
    /// Whether the receiver has been bound to the pipe. It is bound by `new()`.
    pub fn is_receiver_bound(&self) -> bool {
        self.receiver.borrow().is_some()
    }
}

impl FinishOrContinuePageHandler for FinishOrContinueHandler {
    /// `StartBrowsing()`.
    fn start_browsing(&self) {
        self.handle_choice(FinishOrContinueChoice::StartBrowsing);
    }

    /// `ContinueEducation()`.
    fn continue_education(&self) {
        self.handle_choice(FinishOrContinueChoice::ContinueEducation);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::pipe;

    use super::*;

    #[test]
    fn calls_arrive_through_the_pipe_and_run_the_callback_once() {
        let queue = TaskQueue::default();
        let (pending_remote, pending_receiver) = pipe::<dyn FinishOrContinuePageHandler>(&queue);
        let choices: Rc<RefCell<Vec<FinishOrContinueChoice>>> = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&choices);
        let _handler = FinishOrContinueHandler::new(
            Some(Box::new(move |choice| log.borrow_mut().push(choice))),
            pending_receiver,
        );
        let remote = pending_remote.bind();
        remote.call(|handler| handler.start_browsing());
        remote.call(|handler| handler.continue_education());
        queue.run_until_idle();
        // The callback runs once: the second call has no callback left.
        assert_eq!(
            *choices.borrow(),
            vec![FinishOrContinueChoice::StartBrowsing]
        );
    }

    #[test]
    fn direct_calls_run_the_callback() {
        let queue = TaskQueue::default();
        let (_pending_remote, pending_receiver) = pipe::<dyn FinishOrContinuePageHandler>(&queue);
        let seen = Rc::new(Cell::new(None));
        let sink = Rc::clone(&seen);
        let handler = FinishOrContinueHandler::new(
            Some(Box::new(move |choice| sink.set(Some(choice)))),
            pending_receiver,
        );
        assert!(handler.is_receiver_bound());
        handler.continue_education();
        assert_eq!(seen.get(), Some(FinishOrContinueChoice::ContinueEducation));
    }

    #[test]
    #[should_panic]
    fn new_refuses_a_missing_callback() {
        let queue = TaskQueue::default();
        let (_pending_remote, pending_receiver) = pipe::<dyn FinishOrContinuePageHandler>(&queue);
        let _ = FinishOrContinueHandler::new(None, pending_receiver);
    }
}
