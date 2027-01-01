// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/feature_showcase/feature_showcase_handler.h`
//! and `.cc`.
//!
//! The mojom interface `feature_showcase::mojom::FeatureShowcasePageHandler`
//! is generated from `feature_showcase.mojom`, which no crate has. Its two
//! methods are the trait [`FeatureShowcasePageHandler`].
//!
//! The receiver does not own the handler: it is bound to a small target that
//! holds a `Weak` of it, so that the handler and its receiver do not form a
//! cycle.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingReceiver, Receiver};

/// `feature_showcase::mojom::FeatureShowcasePageHandler`.
pub trait FeatureShowcasePageHandler {
    /// `FinishFeatureShowcase()`.
    fn finish_feature_showcase(&self);
    /// `NextStepShown()`.
    fn next_step_shown(&self);
}

/// `FeatureShowcaseHandler`.
pub struct FeatureShowcaseHandler {
    /// `receiver_`: the bound pipe, kept so that the binding lasts as long as
    /// the handler.
    receiver: RefCell<Option<Receiver<dyn FeatureShowcasePageHandler>>>,
    /// `finish_callback_`: a null `OnceClosure` is `None`; it is taken out when
    /// it runs, so that it runs once.
    finish_callback: RefCell<Option<Box<dyn FnOnce()>>>,
    /// `next_step_shown_callback_`: a null `RepeatingClosure` is `None`.
    next_step_shown_callback: Option<Box<dyn Fn()>>,
}

/// The target that the receiver calls. It holds only a `Weak` handler.
struct ReceiverTarget(Weak<FeatureShowcaseHandler>);

impl FeatureShowcasePageHandler for ReceiverTarget {
    fn finish_feature_showcase(&self) {
        if let Some(handler) = self.0.upgrade() {
            handler.finish_feature_showcase();
        }
    }

    fn next_step_shown(&self) {
        if let Some(handler) = self.0.upgrade() {
            handler.next_step_shown();
        }
    }
}

impl FeatureShowcaseHandler {
    /// `FeatureShowcaseHandler(receiver, finish_callback,
    /// next_step_shown_callback)`: binds `receiver` to the new handler.
    pub fn new(
        receiver: PendingReceiver<dyn FeatureShowcasePageHandler>,
        finish_callback: Option<Box<dyn FnOnce()>>,
        next_step_shown_callback: Option<Box<dyn Fn()>>,
    ) -> Rc<Self> {
        let handler = Rc::new(Self {
            receiver: RefCell::new(None),
            finish_callback: RefCell::new(finish_callback),
            next_step_shown_callback,
        });
        let target: Rc<dyn FeatureShowcasePageHandler> =
            Rc::new(ReceiverTarget(Rc::downgrade(&handler)));
        *handler.receiver.borrow_mut() = Some(receiver.bind(target));
        handler
    }
}

impl FeatureShowcasePageHandler for FeatureShowcaseHandler {
    /// `FinishFeatureShowcase()`: runs the finish callback, if it has not run.
    fn finish_feature_showcase(&self) {
        // Taken out first, so that the callback may call back into the handler.
        let callback = self.finish_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback();
        }
    }

    /// `NextStepShown()`: runs the next-step callback, if there is one.
    fn next_step_shown(&self) {
        if let Some(callback) = &self.next_step_shown_callback {
            callback();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::pipe;

    use super::*;

    /// A receiver that nobody has called: the other end is dropped, as with
    /// `mojo::NullReceiver()`.
    fn null_receiver() -> PendingReceiver<dyn FeatureShowcasePageHandler> {
        pipe::<dyn FeatureShowcasePageHandler>(&TaskQueue::default()).1
    }

    #[test]
    fn finish_feature_showcase_runs_callback() {
        let finished = Rc::new(Cell::new(false));
        let flag = Rc::clone(&finished);
        let handler = FeatureShowcaseHandler::new(
            null_receiver(),
            Some(Box::new(move || flag.set(true))),
            None,
        );
        handler.finish_feature_showcase();
        assert!(finished.get());
    }

    #[test]
    fn finish_feature_showcase_runs_callback_once() {
        let count = Rc::new(Cell::new(0));
        let counter = Rc::clone(&count);
        let handler = FeatureShowcaseHandler::new(
            null_receiver(),
            Some(Box::new(move || counter.set(counter.get() + 1))),
            None,
        );
        handler.finish_feature_showcase();
        handler.finish_feature_showcase();
        assert_eq!(count.get(), 1);
    }

    #[test]
    fn next_step_shown_runs_callback() {
        let shown = Rc::new(Cell::new(0));
        let counter = Rc::clone(&shown);
        let handler = FeatureShowcaseHandler::new(
            null_receiver(),
            None,
            Some(Box::new(move || counter.set(counter.get() + 1))),
        );
        handler.next_step_shown();
        handler.next_step_shown();
        assert_eq!(shown.get(), 2);
    }

    #[test]
    fn null_callbacks_do_nothing() {
        let handler = FeatureShowcaseHandler::new(null_receiver(), None, None);
        handler.finish_feature_showcase();
        handler.next_step_shown();
    }
}
