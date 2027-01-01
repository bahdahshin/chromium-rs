// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/extensions/settings_overridden_dialog_controller.h`
//! and `.cc`.
//!
//! The image fetcher of `image_fetcher::ImageFetcher` is not in any crate. It
//! is declared here as an empty trait, which the caller implements.

use ui_base_s1::image_model::VectorIcon;
use url_s2::gurl::GURL;

/// Stands in for `image_fetcher::ImageFetcher`, which no crate has yet.
pub trait ImageFetcher {}

/// The text of the dialog: `std::u16string`.
pub type Text = Vec<u16>;

/// `SettingsOverriddenDialogController::SettingOption::IconSource`: a
/// `std::variant<std::monostate, int, GURL>`.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum IconSource {
    /// No icon: a generic icon is used.
    #[default]
    None,
    /// A bundled theme resource ID.
    ThemeResource(i32),
    /// A remote favicon URL, fetched asynchronously.
    FaviconUrl(GURL),
}

/// `SettingsOverriddenDialogController::SettingOption`: the visual elements of
/// an option in the dialog.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SettingOption {
    /// The primary text of the option.
    pub text: Text,
    /// Additional subtext describing the option.
    pub description: Text,
    /// Describes how to load the option's icon when the dialog view is built.
    pub icon_source: IconSource,
}

/// `SettingsOverriddenDialogController::ShowParams`.
#[derive(Clone, Debug, Default)]
pub struct ShowParams {
    pub dialog_title: Text,
    pub message: Text,
    /// The icon to display, if any. If set, the icon should have all its
    /// colors fully specified; otherwise a placeholder grey color is used.
    pub icon: Option<&'static VectorIcon>,
    /// If set, the dialog presents a radio-button choice between the new and
    /// the previous setting, rather than keep-or-go-back.
    pub previous_setting: Option<SettingOption>,
    pub new_setting: Option<SettingOption>,
}

impl ShowParams {
    /// `ShowParams(dialog_title, dialog_message, icon)`.
    pub fn new(
        dialog_title: Text,
        dialog_message: Text,
        icon: Option<&'static VectorIcon>,
    ) -> Self {
        Self {
            dialog_title,
            message: dialog_message,
            icon,
            previous_setting: None,
            new_setting: None,
        }
    }
}

/// `SettingsOverriddenDialogController::DialogResult`. The values are used
/// in histograms.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum DialogResult {
    /// The user wants to change their settings back to the previous value.
    ChangeSettingsBack = 0,
    /// The user wants to keep the new settings, as configured by the extension.
    KeepNewSettings = 1,
    /// The dialog was dismissed without a decision: close button, escape key,
    /// or similar.
    DialogDismissed = 2,
    /// The dialog was destroyed, e.g. from the parent window closing.
    DialogClosedWithoutUserAction = 3,
}

impl DialogResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::DialogClosedWithoutUserAction;
}

/// `SettingsOverriddenDialogController`: provides the display information of
/// the dialog and handles its result.
pub trait SettingsOverriddenDialogController {
    /// Returns true if the dialog should be displayed. Only called
    /// synchronously from construction.
    fn should_show(&mut self) -> bool;

    /// Returns the `ShowParams` for the dialog. Only called if
    /// `should_show` returned true.
    fn get_show_params(&mut self) -> ShowParams;

    /// Returns the image fetcher used to load option favicons, or `None` if
    /// network icon fetching is unavailable.
    fn get_image_fetcher(&mut self) -> Option<&mut dyn ImageFetcher>;

    /// Notifies the controller that the dialog will be shown.
    fn on_dialog_will_be_shown(&mut self);

    /// Handles the result of the dialog being shown.
    fn handle_dialog_result(&mut self, result: DialogResult);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_option_has_no_icon() {
        let option = SettingOption::default();
        assert_eq!(option.icon_source, IconSource::None);
        assert!(option.text.is_empty());
        assert!(option.description.is_empty());
    }

    #[test]
    fn show_params_constructor_moves_the_arguments() {
        let title: Text = "Title".encode_utf16().collect();
        let message: Text = "Message".encode_utf16().collect();
        let params = ShowParams::new(title.clone(), message.clone(), None);
        assert_eq!(params.dialog_title, title);
        assert_eq!(params.message, message);
        assert!(params.icon.is_none());
        assert!(params.previous_setting.is_none());
        assert!(params.new_setting.is_none());
    }

    #[test]
    fn dialog_result_values_are_used_in_histograms() {
        assert_eq!(DialogResult::ChangeSettingsBack as i32, 0);
        assert_eq!(DialogResult::MAX_VALUE as i32, 3);
    }
}
