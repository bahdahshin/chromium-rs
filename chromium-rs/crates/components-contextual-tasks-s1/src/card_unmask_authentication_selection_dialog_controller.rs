// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/ui/payments/
//! card_unmask_authentication_selection_dialog_controller.h`.
//!
//! The class has only pure virtual methods, so it is a trait. The dialog
//! itself is UI code that is not in the crates. The strings are `Vec<u16>`, as
//! `std::u16string`.

use components_autofill_s4::card_unmask_challenge_option::{
    CardUnmaskChallengeOption, ChallengeOptionId,
};

/// `CardUnmaskAuthenticationSelectionDialogController`.
pub trait CardUnmaskAuthenticationSelectionDialogController {
    /// Called whenever the dialog is closed. If `user_closed_dialog` is true,
    /// the user cancelled the flow or closed the tab. If `server_success` is
    /// true, the payments server answered the current step with a success.
    fn on_dialog_closed(&mut self, user_closed_dialog: bool, server_success: bool);

    /// Called when the OK button is clicked.
    fn on_ok_button_clicked(&mut self);

    /// The window title.
    fn get_window_title(&self) -> Vec<u16>;

    /// The header text of the content.
    fn get_content_header_text(&self) -> Vec<u16>;

    /// The challenge options (text, email, and so on). Each has the option type
    /// and the masked destination to send the challenge to.
    fn get_challenge_options(&self) -> &[CardUnmaskChallengeOption];

    /// The text that describes one authentication mode, such as text message
    /// or email.
    fn get_authentication_mode_label(
        &self,
        challenge_option: &CardUnmaskChallengeOption,
    ) -> Vec<u16>;

    /// The footer text of the content.
    fn get_content_footer_text(&self) -> Vec<u16>;

    /// The label of the OK button.
    fn get_ok_button_label(&self) -> Vec<u16>;

    /// The text shown along with the progress throbber.
    fn get_progress_label(&self) -> Vec<u16>;

    /// Sets the selected challenge option, for the radio button that the user
    /// selected in the dialog view.
    fn set_selected_challenge_option_id(
        &mut self,
        selected_challenge_option_id: &ChallengeOptionId,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A controller with one option, which records what the dialog reported.
    #[derive(Default)]
    struct FakeController {
        options: Vec<CardUnmaskChallengeOption>,
        selected: Option<ChallengeOptionId>,
        closed: Vec<(bool, bool)>,
        ok_clicks: usize,
    }

    impl CardUnmaskAuthenticationSelectionDialogController for FakeController {
        fn on_dialog_closed(&mut self, user_closed_dialog: bool, server_success: bool) {
            self.closed.push((user_closed_dialog, server_success));
        }

        fn on_ok_button_clicked(&mut self) {
            self.ok_clicks += 1;
        }

        fn get_window_title(&self) -> Vec<u16> {
            "Title".encode_utf16().collect()
        }

        fn get_content_header_text(&self) -> Vec<u16> {
            "Header".encode_utf16().collect()
        }

        fn get_challenge_options(&self) -> &[CardUnmaskChallengeOption] {
            &self.options
        }

        fn get_authentication_mode_label(
            &self,
            _challenge_option: &CardUnmaskChallengeOption,
        ) -> Vec<u16> {
            "Label".encode_utf16().collect()
        }

        fn get_content_footer_text(&self) -> Vec<u16> {
            "Footer".encode_utf16().collect()
        }

        fn get_ok_button_label(&self) -> Vec<u16> {
            "OK".encode_utf16().collect()
        }

        fn get_progress_label(&self) -> Vec<u16> {
            "Progress".encode_utf16().collect()
        }

        fn set_selected_challenge_option_id(
            &mut self,
            selected_challenge_option_id: &ChallengeOptionId,
        ) {
            self.selected = Some(selected_challenge_option_id.clone());
        }
    }

    #[test]
    fn dialog_reports_reach_the_controller() {
        let mut controller = FakeController::default();
        let dialog: &mut dyn CardUnmaskAuthenticationSelectionDialogController = &mut controller;
        dialog.on_dialog_closed(true, false);
        dialog.on_ok_button_clicked();
        dialog.set_selected_challenge_option_id(&ChallengeOptionId("option-1".to_owned()));

        assert_eq!(controller.closed, vec![(true, false)]);
        assert_eq!(controller.ok_clicks, 1);
        assert_eq!(
            controller.selected,
            Some(ChallengeOptionId("option-1".to_owned()))
        );
    }

    #[test]
    fn texts_are_utf16() {
        let controller = FakeController::default();
        let dialog: &dyn CardUnmaskAuthenticationSelectionDialogController = &controller;
        assert_eq!(
            dialog.get_window_title(),
            "Title".encode_utf16().collect::<Vec<u16>>()
        );
        assert!(dialog.get_challenge_options().is_empty());
    }
}
