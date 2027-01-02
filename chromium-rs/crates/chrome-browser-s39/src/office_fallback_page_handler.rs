// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/ash/office_fallback/office_fallback_page_handler.{h,cc}`.
//!
//! The mojo receiver is the caller's dispatch, which calls [`OfficeFallbackPageHandler::close`].

use std::cell::RefCell;

/// `mojom::DialogChoice`, from `ash/webui/common/mojom/office_fallback.mojom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DialogChoice {
    Cancel = 0,
    Ok = 1,
    QuickOffice = 2,
    TryAgain = 3,
}

/// The callback that `close` runs.
type CloseCallback = Box<dyn FnOnce(DialogChoice)>;

/// `OfficeFallbackPageHandler`.
pub struct OfficeFallbackPageHandler {
    /// `callback_`: run once by `close`.
    callback: RefCell<Option<CloseCallback>>,
}

impl OfficeFallbackPageHandler {
    /// The constructor. `callback` is run by the first `close`.
    pub fn new(callback: impl FnOnce(DialogChoice) + 'static) -> Self {
        Self {
            callback: RefCell::new(Some(Box::new(callback))),
        }
    }

    /// `Close(DialogChoice)`: runs the callback with `choice`, if it has not
    /// run yet.
    pub fn close(&self, choice: DialogChoice) {
        let callback = self.callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(choice);
        }
    }
}
