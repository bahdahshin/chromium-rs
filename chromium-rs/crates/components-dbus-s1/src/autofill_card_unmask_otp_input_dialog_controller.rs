// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/ui/payments/card_unmask_otp_input_dialog_controller.h`.
//!
//! An interface: the dialog is implemented elsewhere. The methods under
//! `#if BUILDFLAG(IS_ANDROID)` are not part of the Linux or ChromeOS build, and
//! are not ported here.

use std::rc::Weak;

/// The text of a footer, with the offset of its link. `autofill::FooterText`
/// in C++. The text is UTF-16, as `std::u16string` is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FooterText {
    /// The text.
    pub text: Vec<u16>,
    /// The offset of the link in `text`, in UTF-16 code units.
    pub link_offset_in_text: usize,
}

/// The controller of the dialog that asks for a one-time password.
/// `autofill::CardUnmaskOtpInputDialogController` in C++.
pub trait CardUnmaskOtpInputDialogController {
    /// `autofill::CardUnmaskOtpInputDialogView`, which the view implements.
    type View: ?Sized;

    /// Shows the dialog. `create_and_show_view` creates the view and returns a
    /// weak reference to it.
    fn show_dialog(&mut self, create_and_show_view: Box<dyn FnOnce() -> Weak<Self::View>>);

    /// Called when the dialog closes.
    fn on_dialog_closed(&mut self, user_closed_dialog: bool, server_request_succeeded: bool);

    /// Called when the OK button is clicked, with the entered one-time password.
    fn on_ok_button_clicked(&mut self, otp: &[u16]);

    /// Called when the new-code link is clicked.
    fn on_new_code_link_clicked(&mut self);

    /// Returns the title of the dialog.
    fn get_window_title(&self) -> Vec<u16>;

    /// Returns the placeholder text of the one-time password field.
    fn get_textfield_placeholder_text(&self) -> Vec<u16>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn footer_text_defaults_to_empty_text_at_offset_zero() {
        let footer = FooterText::default();
        assert!(footer.text.is_empty());
        assert_eq!(footer.link_offset_in_text, 0);
    }
}
