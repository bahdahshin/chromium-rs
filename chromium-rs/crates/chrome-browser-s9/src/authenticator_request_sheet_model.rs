// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `AuthenticatorRequestSheetModel` of
//! `chrome/browser/ui/webauthn/authenticator_request_sheet_model.h`: the model
//! behind one sheet of the WebAuthn request dialog.
//!
//! The C++ texts are `std::u16string` and are `String` here.

/// `AuthenticatorRequestSheetModel::IllustrationPair`: an illustration for light
/// mode and one for dark mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IllustrationPair<T> {
    pub light: T,
    pub dark: T,
}

impl<T> IllustrationPair<T> {
    /// `IllustrationPair(T in_light, T in_dark)`.
    pub fn new(light: T, dark: T) -> Self {
        Self { light, dark }
    }

    /// `IllustrationPair::get`: the dark illustration if `is_dark`, else the light one.
    pub fn get(&self, is_dark: bool) -> &T {
        if is_dark {
            &self.dark
        } else {
            &self.light
        }
    }
}

/// `AuthenticatorRequestSheetModel::AcceptButtonState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AcceptButtonState {
    /// Button is not visible.
    NotVisible,
    /// Button is visible and interactive.
    Enabled,
    /// Button is visible but not interactive.
    Disabled,
    /// Button is visible, not interactive, and shows a spinner.
    DisabledWithSpinner,
}

/// The protected members `lottie_illustrations_` and `vector_illustrations_` of
/// the C++ base class. Each implementation stores one.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetIllustrations<V> {
    /// Lottie illustrations, represented by their resource ID.
    pub lottie: Option<IllustrationPair<i32>>,
    /// Vector illustrations.
    pub vector: Option<IllustrationPair<V>>,
}

impl<V> Default for SheetIllustrations<V> {
    fn default() -> Self {
        Self {
            lottie: None,
            vector: None,
        }
    }
}

/// `AuthenticatorRequestSheetModel`. The methods that the C++ declares with
/// `= 0` are required, and the others have the defaults of the C++ `.cc` file.
///
/// `VectorIcon` stands for `gfx::VectorIcon`, which no crate provides here.
pub trait AuthenticatorRequestSheetModel {
    /// The type of a vector illustration (`gfx::VectorIcon`).
    type VectorIcon;

    /// The illustrations that the implementation stores.
    fn illustrations(&self) -> &SheetIllustrations<Self::VectorIcon>;

    /// Whether the activity indicator (spinner) is shown.
    fn is_activity_indicator_visible(&self) -> bool;
    /// Whether the cancel button is shown.
    fn is_cancel_button_visible(&self) -> bool;
    /// The label of the cancel button.
    fn get_cancel_button_label(&self) -> String;
    /// The state of the accept button.
    fn get_accept_button_state(&self) -> AcceptButtonState;
    /// The label of the accept button.
    fn get_accept_button_label(&self) -> String;

    /// Whether the GPM settings button is shown.
    fn is_gpm_settings_button_visible(&self) -> bool {
        false
    }
    /// Whether the other-mechanism button is shown.
    fn is_other_mechanism_button_visible(&self) -> bool {
        false
    }
    /// Whether the forgot-GPM-PIN button is shown.
    fn is_forgot_gpm_pin_button_visible(&self) -> bool {
        false
    }
    /// Whether the GPM PIN options button is shown.
    fn is_gpm_pin_options_button_visible(&self) -> bool {
        false
    }
    /// The label of the other-mechanism button.
    fn get_other_mechanism_button_label(&self) -> String {
        String::new()
    }

    /// The title of the step.
    fn get_step_title(&self) -> String;
    /// The description of the step.
    fn get_step_description(&self) -> String;
    /// Additional descriptions of the step.
    fn get_additional_descriptions(&self) -> Vec<String> {
        Vec::new()
    }
    /// The error text, or an empty string.
    fn get_error(&self) -> String {
        String::new()
    }
    /// The hint text, or an empty string.
    fn get_hint(&self) -> String {
        String::new()
    }

    /// The user pressed Back.
    fn on_back(&mut self);
    /// The user pressed Accept.
    fn on_accept(&mut self);
    /// The user pressed Cancel.
    fn on_cancel(&mut self);
    /// The user pressed the GPM settings button.
    fn on_open_gpm_settings_button_pressed(&mut self) {}
    /// The user chose to forget the GPM PIN.
    fn on_forgot_gpm_pin(&self) {}
    /// The user chose a GPM PIN option.
    fn on_gpm_pin_option_chosen(&self, is_arbitrary: bool) {
        let _ = is_arbitrary;
    }

    /// `lottie_illustrations()`: a copy of the stored Lottie illustrations.
    fn lottie_illustrations(&self) -> Option<IllustrationPair<i32>> {
        self.illustrations().lottie
    }

    /// `vector_illustrations()`: references to the stored vector illustrations.
    fn vector_illustrations(&self) -> Option<IllustrationPair<&Self::VectorIcon>> {
        self.illustrations()
            .vector
            .as_ref()
            .map(|pair| IllustrationPair {
                light: &pair.light,
                dark: &pair.dark,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Model {
        illustrations: SheetIllustrations<&'static str>,
        accepted: u32,
    }

    impl AuthenticatorRequestSheetModel for Model {
        type VectorIcon = &'static str;

        fn illustrations(&self) -> &SheetIllustrations<&'static str> {
            &self.illustrations
        }
        fn is_activity_indicator_visible(&self) -> bool {
            true
        }
        fn is_cancel_button_visible(&self) -> bool {
            true
        }
        fn get_cancel_button_label(&self) -> String {
            "Cancel".to_string()
        }
        fn get_accept_button_state(&self) -> AcceptButtonState {
            AcceptButtonState::DisabledWithSpinner
        }
        fn get_accept_button_label(&self) -> String {
            "Next".to_string()
        }
        fn get_step_title(&self) -> String {
            "Title".to_string()
        }
        fn get_step_description(&self) -> String {
            "Description".to_string()
        }
        fn on_back(&mut self) {}
        fn on_accept(&mut self) {
            self.accepted += 1;
        }
        fn on_cancel(&mut self) {}
    }

    #[test]
    fn illustration_pair_picks_light_or_dark() {
        let pair = IllustrationPair::new(1, 2);
        assert_eq!(*pair.get(false), 1);
        assert_eq!(*pair.get(true), 2);
    }

    #[test]
    fn default_methods_match_the_cpp_defaults() {
        let mut model = Model {
            illustrations: SheetIllustrations::default(),
            accepted: 0,
        };
        assert!(!model.is_gpm_settings_button_visible());
        assert!(!model.is_other_mechanism_button_visible());
        assert!(!model.is_forgot_gpm_pin_button_visible());
        assert!(!model.is_gpm_pin_options_button_visible());
        assert_eq!(model.get_other_mechanism_button_label(), "");
        assert!(model.get_additional_descriptions().is_empty());
        assert_eq!(model.get_error(), "");
        assert_eq!(model.get_hint(), "");
        model.on_open_gpm_settings_button_pressed();
        model.on_forgot_gpm_pin();
        model.on_gpm_pin_option_chosen(true);
        model.on_accept();
        assert_eq!(model.accepted, 1);
        assert_eq!(
            model.get_accept_button_state(),
            AcceptButtonState::DisabledWithSpinner
        );
    }

    #[test]
    fn illustrations_are_returned_from_the_stored_members() {
        let model = Model {
            illustrations: SheetIllustrations {
                lottie: Some(IllustrationPair::new(10, 11)),
                vector: Some(IllustrationPair::new("light.icon", "dark.icon")),
            },
            accepted: 0,
        };
        assert_eq!(
            model.lottie_illustrations(),
            Some(IllustrationPair::new(10, 11))
        );
        let vector = model.vector_illustrations().expect("vector illustrations");
        assert_eq!(**vector.get(true), "dark.icon");
        assert_eq!(**vector.get(false), "light.icon");
    }

    #[test]
    fn missing_illustrations_are_none() {
        let model = Model {
            illustrations: SheetIllustrations::default(),
            accepted: 0,
        };
        assert_eq!(model.lottie_illustrations(), None);
        assert!(model.vector_illustrations().is_none());
    }
}
