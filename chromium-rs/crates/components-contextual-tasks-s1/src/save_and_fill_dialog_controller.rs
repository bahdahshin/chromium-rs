// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/ui/payments/
//! save_and_fill_dialog_controller.h`.
//!
//! The class has only pure virtual methods, so it is a trait. The header's
//! desktop-only part (everything except Android and iOS) is ported, and Linux
//! and ChromeOS are desktop. The strings are `Vec<u16>`, as `std::u16string`.
//! `GetWeakPtr` returns a `Weak` to the implementation, as `base::WeakPtr`.

use std::rc::Weak;

use components_autofill_s11::payments_autofill_client::UserProvidedCardSaveAndFillDetails;
use components_autofill_s4::legal_message_line::LegalMessageLines;

/// `SaveAndFillDialogState`: the state of the Save and Fill dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveAndFillDialogState {
    /// The local version of the dialog.
    LocalDialog,
    /// A pending state, with a throbber, while the preflight call is answered.
    PendingDialog,
    /// The upload version of the dialog.
    UploadDialog,
}

/// `SaveAndFillDialogController`.
pub trait SaveAndFillDialogController {
    /// The window title.
    fn get_window_title(&self) -> Vec<u16>;

    /// The explanatory message.
    fn get_explanatory_message(&self) -> Vec<u16>;

    /// The label of the card number field.
    fn get_card_number_label(&self) -> Vec<u16>;

    /// The label of the CVC field.
    fn get_cvc_label(&self) -> Vec<u16>;

    /// The label of the expiration date field.
    fn get_expiration_date_label(&self) -> Vec<u16>;

    /// The label of the name on card field.
    fn get_name_on_card_label(&self) -> Vec<u16>;

    /// The text of the accept button.
    fn get_accept_button_text(&self) -> Vec<u16>;

    /// The error shown for an invalid card number.
    fn get_invalid_card_number_error_message(&self) -> Vec<u16>;

    /// The error shown for an invalid CVC.
    fn get_invalid_cvc_error_message(&self) -> Vec<u16>;

    /// The error shown for an invalid expiration date.
    fn get_invalid_expiration_date_error_message(&self) -> Vec<u16>;

    /// The error shown for an invalid name on card.
    fn get_invalid_name_on_card_error_message(&self) -> Vec<u16>;

    /// Formats the expiration date input as `MM/YY`. A slash is added after the
    /// user types the month digits, and removed when the user deletes the year
    /// digits. `new_cursor_position` is set to the cursor position after the
    /// formatting.
    fn format_expiration_date_input(
        &self,
        input: &[u16],
        old_cursor_position: usize,
        new_cursor_position: &mut usize,
    ) -> Vec<u16>;

    /// The current state of the dialog: a local save, an upload save, or a
    /// pending state while the preflight response is awaited.
    fn get_dialog_state(&self) -> SaveAndFillDialogState;

    /// Whether the text is a valid credit card number.
    fn is_valid_credit_card_number(&self, input_text: &[u16]) -> bool;

    /// Whether the text is a valid CVC.
    fn is_valid_cvc(&self, input_text: &[u16]) -> bool;

    /// Whether the text is a valid expiration date.
    fn is_valid_expiration_date(&self, expiration_date: &[u16]) -> bool;

    /// Whether the text is a valid name on card.
    fn is_valid_name_on_card(&self, input_text: &[u16]) -> bool;

    /// The legal message lines. Empty if no legal message is shown.
    fn get_legal_message_lines(&self) -> &LegalMessageLines;

    /// Dismisses the dialog by destroying its view and widget.
    fn dismiss(&mut self);

    /// Called when the user accepts the dialog.
    fn on_user_accepted_dialog(
        &mut self,
        user_provided_card_save_and_fill_details: &UserProvidedCardSaveAndFillDetails,
    );

    /// Called when the user cancels the dialog.
    fn on_user_canceled_dialog(&mut self);

    /// A weak pointer to this controller.
    fn get_weak_ptr(&self) -> Weak<dyn SaveAndFillDialogController>;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Formats `MM/YY` and keeps the state, to check the trait is usable as an
    /// object.
    struct FakeDialog {
        state: SaveAndFillDialogState,
        accepted: usize,
        dismissed: bool,
    }

    impl SaveAndFillDialogController for FakeDialog {
        fn get_window_title(&self) -> Vec<u16> {
            "Save card".encode_utf16().collect()
        }
        fn get_explanatory_message(&self) -> Vec<u16> {
            Vec::new()
        }
        fn get_card_number_label(&self) -> Vec<u16> {
            "Card number".encode_utf16().collect()
        }
        fn get_cvc_label(&self) -> Vec<u16> {
            "CVC".encode_utf16().collect()
        }
        fn get_expiration_date_label(&self) -> Vec<u16> {
            "Expiration".encode_utf16().collect()
        }
        fn get_name_on_card_label(&self) -> Vec<u16> {
            "Name".encode_utf16().collect()
        }
        fn get_accept_button_text(&self) -> Vec<u16> {
            "Save".encode_utf16().collect()
        }
        fn get_invalid_card_number_error_message(&self) -> Vec<u16> {
            Vec::new()
        }
        fn get_invalid_cvc_error_message(&self) -> Vec<u16> {
            Vec::new()
        }
        fn get_invalid_expiration_date_error_message(&self) -> Vec<u16> {
            Vec::new()
        }
        fn get_invalid_name_on_card_error_message(&self) -> Vec<u16> {
            Vec::new()
        }
        fn format_expiration_date_input(
            &self,
            input: &[u16],
            _old_cursor_position: usize,
            new_cursor_position: &mut usize,
        ) -> Vec<u16> {
            *new_cursor_position = input.len();
            input.to_vec()
        }
        fn get_dialog_state(&self) -> SaveAndFillDialogState {
            self.state
        }
        fn is_valid_credit_card_number(&self, input_text: &[u16]) -> bool {
            !input_text.is_empty()
        }
        fn is_valid_cvc(&self, input_text: &[u16]) -> bool {
            input_text.len() == 3
        }
        fn is_valid_expiration_date(&self, expiration_date: &[u16]) -> bool {
            expiration_date.len() == 5
        }
        fn is_valid_name_on_card(&self, input_text: &[u16]) -> bool {
            !input_text.is_empty()
        }
        fn get_legal_message_lines(&self) -> &LegalMessageLines {
            static EMPTY: LegalMessageLines = Vec::new();
            &EMPTY
        }
        fn dismiss(&mut self) {
            self.dismissed = true;
        }
        fn on_user_accepted_dialog(
            &mut self,
            _user_provided_card_save_and_fill_details: &UserProvidedCardSaveAndFillDetails,
        ) {
            self.accepted += 1;
        }
        fn on_user_canceled_dialog(&mut self) {}
        fn get_weak_ptr(&self) -> Weak<dyn SaveAndFillDialogController> {
            Weak::<FakeDialog>::new()
        }
    }

    #[test]
    fn dialog_state_values_are_distinct() {
        assert_ne!(
            SaveAndFillDialogState::LocalDialog,
            SaveAndFillDialogState::PendingDialog
        );
        assert_ne!(
            SaveAndFillDialogState::PendingDialog,
            SaveAndFillDialogState::UploadDialog
        );
    }

    #[test]
    fn controller_is_usable_as_an_object() {
        let mut fake = FakeDialog {
            state: SaveAndFillDialogState::UploadDialog,
            accepted: 0,
            dismissed: false,
        };
        let dialog: &mut dyn SaveAndFillDialogController = &mut fake;
        assert_eq!(
            dialog.get_dialog_state(),
            SaveAndFillDialogState::UploadDialog
        );
        assert!(dialog.is_valid_cvc(&[b'1' as u16, b'2' as u16, b'3' as u16]));
        assert!(!dialog.is_valid_cvc(&[]));
        let mut cursor = 0;
        let formatted =
            dialog.format_expiration_date_input(&[b'1' as u16, b'2' as u16], 0, &mut cursor);
        assert_eq!(formatted.len(), 2);
        assert_eq!(cursor, 2);
        dialog.dismiss();
        assert!(fake.dismissed);
        assert_eq!(fake.accepted, 0);
    }
}
