// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/manage_passwords_referrer.h`.
//!
//! The values are recorded in metrics. The C++ values that were deprecated
//! (5, 14, 21 and 27) are not used, and are not reused here.

/// `ManagePasswordsReferrer`: where the user came from when they opened the
/// password manager.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ManagePasswordsReferrer {
    /// Corresponds to Chrome's settings page.
    ChromeSettings = 0,
    /// Corresponds to the manage passwords bubble when clicking the key icon.
    ManagePasswordsBubble = 1,
    /// Corresponds to the context menu following a right click into a password
    /// field. Only used on desktop.
    PasswordContextMenu = 2,
    /// Corresponds to the password dropdown shown when clicking into a password
    /// field.
    PasswordDropdown = 3,
    /// Corresponds to the bubble shown when clicking the key icon after a
    /// password was generated.
    PasswordGenerationConfirmation = 4,
    /// Corresponds to the passwords accessory sheet on Android, triggered by
    /// tapping on the key icon in the keyboard accessory bar.
    PasswordsAccessorySheet = 6,
    /// Corresponds to the touch to fill bottom sheet that replaces the dropdown.
    /// Only used on Android.
    TouchToFill = 7,
    /// The bubble notifying the user that the last compromised password was
    /// updated.
    SafeStateBubble = 8,
    /// The dialog notifying a user about compromised credentials on sign in. Only
    /// used on iOS.
    PasswordBreachDialog = 9,
    /// On Android, the Safety Check UI in settings opens the passwords page if no
    /// check was performed.
    SafetyCheck = 10,
    /// On Desktop, the Google Password Manager link was clicked in the footer of
    /// Save/Update bubble.
    SaveUpdateBubble = 11,
    /// On Desktop, the Google Password Manager link was clicked in the password
    /// generation prompt in the Autofill dropdown.
    PasswordGenerationPrompt = 12,
    /// Corresponds to the situation when Chrome opens native Password Manager UI
    /// when navigating to specified website.
    PasswordsGoogleWebsite = 13,
    /// On Mac, Win and ChromeOS, after enabling Biometric authentication before
    /// filling, a confirmation dialog is shown with instructions on how to control
    /// the feature from settings.
    BiometricAuthenticationBeforeFillingDialog = 15,
    /// The Password Manager item was clicked in the Chrome menu.
    ChromeMenuItem = 16,
    /// On Desktop, the bubble that notifies the user that some of the password
    /// stored for the current site have been received via the password sharing
    /// feature from other users.
    SharedPasswordsNotificationBubble = 17,
    /// On iOS, the Search Passwords homescreen widget that opens the Password
    /// manager in search mode.
    SearchPasswordsWidget = 18,
    /// On Desktop, the Google Password Manager link was clicked in the footer of
    /// AddUsername bubble.
    AddUsernameBubble = 19,
    /// On iOS, the "Manage Passwords" omnibox pedal suggestion was tapped.
    OmniboxPedalSuggestion = 20,
    /// Corresponds to the manage password details bubble when clicking on the key
    /// icon and navigating to the details view of a particular password.
    ManagePasswordDetailsBubble = 22,
    /// On Desktop, the bubble that notifies the user that a passkey was saved.
    PasskeySavedConfirmationBubble = 23,
    /// On Desktop, the bubble that notifies the user that a passkey was deleted.
    PasskeyDeletedConfirmationBubble = 24,
    /// On Desktop, the bubble that notifies the user that a passkey was updated.
    PasskeyUpdatedConfirmationBubble = 25,
    /// On Desktop, the bubble notifies the user that a passkey was deleted
    /// because it was not accepted.
    PasskeyNotAcceptedBubble = 26,
    /// The bubble that notifies the user that a passkey was created automatically
    /// in GPM to upgrade an existing, matching password credential.
    PasskeyUpgradeBubble = 28,
    /// The bubble informing user about the password change flow state (shown when
    /// clicking on the omnibox icon while the password change is running).
    PasswordChangeInfoBubble = 29,
    /// Corresponds to the Autofill and passwords settings page on mobile.
    ChromeSettingsAutofillAndPasswords = 30,
}

impl ManagePasswordsReferrer {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ChromeSettingsAutofillAndPasswords;
}
