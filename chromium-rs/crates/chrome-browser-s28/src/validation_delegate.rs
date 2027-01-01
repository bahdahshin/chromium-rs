// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/views/payments/validation_delegate.h` and `.cc`.
//!
//! The C++ class is an interface with two default methods. The text is UTF-16,
//! as `std::u16string` is, and the views types are associated types.

/// `payments::ValidationDelegate`.
pub trait ValidationDelegate {
    /// `views::Textfield`.
    type Textfield;
    /// `payments::ValidatingCombobox`.
    type ValidatingCombobox;

    /// `ShouldFormat()`: false unless overridden.
    fn should_format(&self) -> bool {
        false
    }

    /// `Format()`. The C++ default is `NOTREACHED()`, so it panics unless the
    /// delegate overrides it, as `should_format()` must then be true.
    fn format(&self, _text: &[u16]) -> Vec<u16> {
        panic!("ValidationDelegate::Format is not implemented by this delegate");
    }

    /// Only the delegate knows how to validate the input fields. Returns the
    /// validity and, if it is not valid, the error message.
    fn is_valid_textfield(&self, textfield: &Self::Textfield, error_message: &mut Vec<u16>)
        -> bool;

    /// Validates a combobox.
    fn is_valid_combobox(
        &self,
        combobox: &Self::ValidatingCombobox,
        error_message: &mut Vec<u16>,
    ) -> bool;

    /// Notifies the delegate that the text of a field changed. `was_blurred`
    /// tells whether the user has yet to blur the field once.
    fn textfield_value_changed(&self, textfield: &Self::Textfield, was_blurred: bool) -> bool;

    /// Notifies the delegate that the value of a combobox changed.
    fn combobox_value_changed(&self, combobox: &Self::ValidatingCombobox) -> bool;

    /// The model of the combobox changed, e.g. because it was filled
    /// asynchronously, as for the state field.
    fn combobox_model_changed(&self, combobox: &Self::ValidatingCombobox);
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Delegate;

    impl ValidationDelegate for Delegate {
        type Textfield = ();
        type ValidatingCombobox = ();

        fn is_valid_textfield(&self, _textfield: &(), _error_message: &mut Vec<u16>) -> bool {
            true
        }

        fn is_valid_combobox(&self, _combobox: &(), _error_message: &mut Vec<u16>) -> bool {
            true
        }

        fn textfield_value_changed(&self, _textfield: &(), _was_blurred: bool) -> bool {
            true
        }

        fn combobox_value_changed(&self, _combobox: &()) -> bool {
            true
        }

        fn combobox_model_changed(&self, _combobox: &()) {}
    }

    #[test]
    fn should_format_is_false_by_default() {
        assert!(!Delegate.should_format());
    }

    #[test]
    #[should_panic]
    fn format_is_not_reached_by_default() {
        let _ = Delegate.format(&[0x41]);
    }
}
