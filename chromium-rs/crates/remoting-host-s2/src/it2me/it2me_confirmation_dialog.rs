// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/it2me/it2me_confirmation_dialog.h`.
//!
//! The C++ `It2MeConfirmationDialogFactory::Create()` is missing. On Linux it is
//! defined in `it2me/it2me_confirmation_dialog_linux.cc`, which no crate has.

use chromium_base::time::TimeDelta;

/// Result of the confirmation dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Result {
    Ok,
    Cancel,
}

/// The style of the dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogStyle {
    Enterprise,
    Consumer,
}

/// `It2MeConfirmationDialog::ResultCallback`.
pub type ResultCallback = Box<dyn FnOnce(Result)>;

/// Interface for a dialog that confirms an It2Me session with the user. All
/// methods, except the constructor, run on the UI thread.
pub trait It2MeConfirmationDialog {
    /// Shows the dialog. `callback` runs with the user's selection, and does not
    /// run if the dialog is destroyed.
    fn show(&mut self, remote_user_email: &str, callback: ResultCallback);

    /// Sets whether the dialog's inputs are disabled. The default does nothing.
    fn set_disable_inputs(&mut self, _disable: bool) {}
}

/// `It2MeConfirmationDialogFactory`. Its fields are used only on ChromeOS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct It2MeConfirmationDialogFactory {
    dialog_style: DialogStyle,
    auto_accept_timeout: TimeDelta,
}

impl It2MeConfirmationDialogFactory {
    /// A factory for dialogs of `dialog_style`. The auto accept timeout is
    /// zero.
    pub fn new(dialog_style: DialogStyle) -> Self {
        Self {
            dialog_style,
            auto_accept_timeout: TimeDelta::default(),
        }
    }

    /// A factory for dialogs of `dialog_style` that accept on their own after
    /// `auto_accept_timeout`.
    pub fn with_auto_accept_timeout(
        dialog_style: DialogStyle,
        auto_accept_timeout: TimeDelta,
    ) -> Self {
        Self {
            dialog_style,
            auto_accept_timeout,
        }
    }

    /// The dialog style.
    pub fn dialog_style(&self) -> DialogStyle {
        self.dialog_style
    }
}
