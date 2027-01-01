// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/signin/signin_modal_dialog.h` and `.cc`.
//!
//! The virtual methods are the trait [`SigninModalDialog`]. The close callback
//! is kept by [`SigninModalDialogBase`], which the implementations hold.

use std::cell::RefCell;

/// The virtual methods of `SigninModalDialog`.
pub trait SigninModalDialog {
    /// The web contents of the modal dialog, for testing.
    type WebContents;

    /// Closes the sign-in dialog. This may destroy the dialog, so the caller
    /// must not use it afterwards.
    fn close_modal_dialog(&self);

    /// Requests a resize of the native view hosting the web contents. `height`
    /// is the total height of the content, in pixels.
    fn resize_native_view(&self, height: i32);

    /// Returns the web contents of the modal dialog for testing.
    fn get_modal_dialog_web_contents_for_testing(&self) -> Option<Self::WebContents>;
}

/// The data of `SigninModalDialog`: the close callback.
pub struct SigninModalDialogBase {
    on_close_callback: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl SigninModalDialogBase {
    /// `SigninModalDialog(on_close_callback)`.
    ///
    /// # Panics
    ///
    /// Panics if `on_close_callback` is `None`, as the C++ `CHECK` does.
    pub fn new(on_close_callback: Option<Box<dyn FnOnce()>>) -> Self {
        assert!(
            on_close_callback.is_some(),
            "SigninModalDialog: null close callback"
        );
        Self {
            on_close_callback: RefCell::new(on_close_callback),
        }
    }

    /// `NotifyModalDialogClosed()`: calls the close callback. It must be called
    /// exactly once per dialog's lifetime.
    ///
    /// # Panics
    ///
    /// Panics if the callback has already run, as the C++ `CHECK` does.
    pub fn notify_modal_dialog_closed(&self) {
        // Taken out, so that the callback may use this object while it runs.
        let callback = self.on_close_callback.borrow_mut().take();
        let Some(callback) = callback else {
            panic!("SigninModalDialog: NotifyModalDialogClosed called twice");
        };
        callback();
    }
}

impl Drop for SigninModalDialogBase {
    fn drop(&mut self) {
        debug_assert!(
            self.on_close_callback.borrow().is_none(),
            "NotifyModalDialogClosed() must have been called before `this` is destroyed."
        );
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    #[test]
    fn notify_runs_the_close_callback_once() {
        let closed = Rc::new(Cell::new(0));
        let counter = Rc::clone(&closed);
        let base = SigninModalDialogBase::new(Some(Box::new(move || {
            counter.set(counter.get() + 1);
        })));
        assert_eq!(closed.get(), 0);
        base.notify_modal_dialog_closed();
        assert_eq!(closed.get(), 1);
    }

    #[test]
    #[should_panic]
    fn new_rejects_a_missing_callback() {
        let _ = SigninModalDialogBase::new(None);
    }
}
