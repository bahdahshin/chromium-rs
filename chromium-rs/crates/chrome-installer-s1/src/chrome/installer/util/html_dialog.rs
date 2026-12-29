// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/installer/util/html_dialog.h`.
//!
//! The dialog is shown by a native implementation, which the caller supplies
//! through [`HtmlDialog`]. The window handle `void*` is a `usize` here. The
//! dialog's own `.cc` file is not in this slice, so `EulaHTMLDialog` and
//! `CreateNativeHTMLDialog` are not ported.

/// `HTMLDialog::DialogResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogResult {
    /// `HTML_DLG_ERROR`: the dialog could not be shown.
    Error = 0,
    /// `HTML_DLG_ACCEPT`: the user accepted (accept, ok, yes buttons).
    Accept = 1,
    /// `HTML_DLG_DECLINE`: the user declined (cancel, no, abort buttons).
    Decline = 2,
    /// `HTML_DLG_RETRY`: the user wants to retry the action.
    Retry = 3,
    /// `HTML_DLG_IGNORE`: the user wants to ignore the error and continue.
    Ignore = 4,
    /// `HTML_DLG_TIMEOUT`: the dialog timed out, and the defaults apply.
    Timeout = 5,
    /// `HTML_DLG_EXTRA`: there is extra data as a string. See
    /// [`HtmlDialog::get_extra_result`].
    Extra = 6,
}

/// `HTMLDialog::CustomizationCallback`: changes the appearance of a dialog.
pub trait CustomizationCallback {
    /// `OnBeforeCreation(extra)`: called before the native window is created.
    /// `extra` is the string the rendering engine gets, if any.
    fn on_before_creation(&mut self, extra: &mut Option<String>);

    /// `OnBeforeDisplay(window)`: the native window has been created and is
    /// about to be visible. `window` is its handle.
    fn on_before_display(&mut self, window: usize);
}

/// `installer::HTMLDialog`: an HTML dialog that is shown modally.
pub trait HtmlDialog {
    /// `ShowModal(parent_window, callback)`: shows the HTML in a modal dialog.
    /// Each native implementation maps the user's action to one of the
    /// [`DialogResult`] values. Call this only from the main or UI thread.
    fn show_modal(
        &mut self,
        parent_window: usize,
        callback: Option<&mut dyn CustomizationCallback>,
    ) -> DialogResult;

    /// `GetExtraResult()`: when `show_modal` returned `Extra`, the extra data.
    fn get_extra_result(&mut self) -> String;
}

/// `installer::EulaHTMLDialog::Outcome`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EulaOutcome {
    /// `REJECTED`: declined, from `Accept`, or any failure.
    Rejected,
    /// `ACCEPTED`: accepted without the opt-in, from `Decline`.
    Accepted,
    /// `ACCEPTED_OPT_IN`: accepted with the opt-in, from `Extra`.
    AcceptedOptIn,
}

/// `installer::EulaHTMLDialog`. Its methods are defined in `html_dialog.cc`,
/// which is not in this slice, so only the interface is here.
pub trait EulaHtmlDialog {
    /// `ShowModal()`: shows the dialog and blocks for the user's input.
    fn show_modal(&mut self) -> EulaOutcome;
}

/// `installer::CreateNativeHTMLDialog(url, param)`. Its definition is not in
/// this slice, so only the interface is here.
pub trait HtmlDialogFactory {
    /// `CreateNativeHTMLDialog(url, param)`. `None` when no dialog is made.
    fn create_native_html_dialog(&self, url: &str, param: &str) -> Option<Box<dyn HtmlDialog>>;
}
