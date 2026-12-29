// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/cancellation.h` and `cancellation.cc`.
//!
//! `Cancellation` is shared with `Rc`. Its methods take `&self`, so callers do
//! not need `&mut`, as in C++.

use std::cell::RefCell;

/// `CancelMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CancelMode {
    /// Deletes partial download state. Used when the update won't be retried
    /// soon, for example on explicit cancel or uninstall.
    #[default]
    DeletePartialDownload,
    /// Asks the downloader to keep partial download state so a later update can
    /// reuse it.
    KeepPartialDownload,
}

/// `CancelCallback`.
pub type CancelCallback = Box<dyn FnOnce(CancelMode)>;

#[derive(Default)]
struct State {
    cancelled: bool,
    cancel_mode: CancelMode,
    task: Option<CancelCallback>,
}

/// `update_client::Cancellation`.
#[derive(Default)]
pub struct Cancellation {
    state: RefCell<State>,
}

impl Cancellation {
    /// `Cancellation()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Same as `cancel_with_mode(CancelMode::DeletePartialDownload)`.
    pub fn cancel(&self) {
        self.cancel_with_mode(CancelMode::DeletePartialDownload);
    }

    /// Triggers cancellation with `mode`. Only the first call's `mode` is used.
    /// The registered callback runs after the state is updated, with no borrow
    /// held, so it may call back into this object.
    pub fn cancel_with_mode(&self, mode: CancelMode) {
        let task = {
            let mut state = self.state.borrow_mut();
            if state.cancelled {
                return;
            }
            state.cancelled = true;
            state.cancel_mode = mode;
            state.task.take()
        };
        if let Some(task) = task {
            task(mode);
        }
    }

    /// Returns whether cancellation was triggered.
    pub fn is_cancelled(&self) -> bool {
        self.state.borrow().cancelled
    }

    /// Registers `callback` to run on cancel, replacing any previously
    /// registered callback. If the cancellation already happened, `callback`
    /// runs now with the mode of the first cancellation. `None` means no
    /// callback.
    pub fn on_cancel(&self, callback: Option<CancelCallback>) {
        let (run_now, mode, replaced) = {
            let mut state = self.state.borrow_mut();
            if state.cancelled {
                (callback, state.cancel_mode, None)
            } else {
                let replaced = std::mem::replace(&mut state.task, callback);
                (None, state.cancel_mode, replaced)
            }
        };
        // Drop the replaced callback, and run the new one, outside the borrow.
        drop(replaced);
        if let Some(callback) = run_now {
            callback(mode);
        }
    }

    /// Unregisters the cancellation callback. It is dropped outside the borrow.
    pub fn clear(&self) {
        let task = self.state.borrow_mut().task.take();
        drop(task);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use super::*;

    #[test]
    fn cancels() {
        let c = Cancellation::new();
        let mode = Rc::new(Cell::new(None));
        let m = mode.clone();
        c.on_cancel(Some(Box::new(move |mode| m.set(Some(mode)))));
        c.cancel();
        assert_eq!(mode.get(), Some(CancelMode::DeletePartialDownload));
    }

    #[test]
    fn cancels_if_already_cancelled() {
        let c = Cancellation::new();
        let mode = Rc::new(Cell::new(None));
        c.cancel();
        let m = mode.clone();
        c.on_cancel(Some(Box::new(move |mode| m.set(Some(mode)))));
        assert_eq!(mode.get(), Some(CancelMode::DeletePartialDownload));
    }

    #[test]
    fn clears() {
        let c = Cancellation::new();
        let run = Rc::new(Cell::new(false));
        let r = run.clone();
        c.on_cancel(Some(Box::new(move |_| r.set(true))));
        c.clear();
        c.cancel();
        assert!(!run.get());
    }

    #[test]
    fn is_cancelled() {
        let c = Cancellation::new();
        assert!(!c.is_cancelled());
        c.cancel();
        assert!(c.is_cancelled());
    }

    #[test]
    fn replaces() {
        let c = Cancellation::new();
        let run1 = Rc::new(Cell::new(false));
        let run2 = Rc::new(Cell::new(false));
        let r1 = run1.clone();
        c.on_cancel(Some(Box::new(move |_| r1.set(true))));
        c.clear();
        let r2 = run2.clone();
        c.on_cancel(Some(Box::new(move |_| r2.set(true))));
        c.cancel();
        assert!(!run1.get());
        assert!(run2.get());
    }

    #[test]
    fn cancel_with_mode_passes_first_mode() {
        let c = Cancellation::new();
        let modes = Rc::new(RefCell::new(Vec::new()));
        let m = modes.clone();
        c.on_cancel(Some(Box::new(move |mode| m.borrow_mut().push(mode))));
        c.cancel_with_mode(CancelMode::KeepPartialDownload);
        c.cancel();
        c.cancel_with_mode(CancelMode::DeletePartialDownload);
        assert_eq!(*modes.borrow(), vec![CancelMode::KeepPartialDownload]);
        let m = modes.clone();
        c.on_cancel(Some(Box::new(move |mode| m.borrow_mut().push(mode))));
        assert_eq!(
            *modes.borrow(),
            vec![
                CancelMode::KeepPartialDownload,
                CancelMode::KeepPartialDownload
            ]
        );
    }

    #[test]
    fn cancel_twice_runs_callback_once() {
        let c = Cancellation::new();
        let calls = Rc::new(Cell::new(0));
        let n = calls.clone();
        c.on_cancel(Some(Box::new(move |_| n.set(n.get() + 1))));
        c.cancel();
        c.cancel();
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn null_callback_is_no_op() {
        let c = Cancellation::new();
        c.on_cancel(None);
        c.cancel();
        assert!(c.is_cancelled());
        c.on_cancel(None);
    }

    #[test]
    fn callback_may_call_back_into_cancellation() {
        let c = Rc::new(Cancellation::new());
        let inner = c.clone();
        c.on_cancel(Some(Box::new(move |_| {
            assert!(inner.is_cancelled());
            inner.clear();
        })));
        c.cancel();
    }
}
