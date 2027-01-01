// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/input_method/editor_consent_enums.h`.
//!
//! The enumerators of the C++ enums keep the values that C++ gives them in
//! order, starting at 0. The commented-out `kBlockedByManagedStatus_DEPRECATRD`
//! takes no value.

/// `PromoCardAction`: what the user did with the promo card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PromoCardAction {
    /// The user explicitly hits 'Learn More' to proceed to use the feature.
    Accept = 0,
    /// The user explicitly declines the promo card.
    Decline = 1,
    /// The user dismisses the promo card.
    Dismiss = 2,
}

/// `ConsentAction : int`: what the user did with the consent dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ConsentAction {
    /// The user explicitly hits "Yes/Agree".
    Approve = 0,
    /// The user explicitly hits "No/Disagree".
    Decline = 1,
}

/// `EditorOpportunityMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EditorOpportunityMode {
    InvalidInput = 0,
    Rewrite = 1,
    Write = 2,
    NotAllowedForUse = 3,
}

/// `EditorBlockedReason`: why the editor is blocked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EditorBlockedReason {
    /// Blocked because the consent status does not satisfy.
    BlockedByConsent = 0,
    /// Blocked because the setting toggle is switched off.
    BlockedBySetting = 1,
    /// Blocked because the text is too long.
    BlockedByTextLength = 2,
    /// Blocked because the selection is invalid. E.g., the selection causes the
    /// UTF conversion to fail.
    BlockedByInvalidSelection = 3,
    /// Blocked because the focused text input is in a URL on the URL denylist.
    BlockedByUrl = 4,
    /// Blocked because the focused text input is in an app on the app denylist.
    BlockedByApp = 5,
    /// Blocked because the current active input method is not supported.
    BlockedByInputMethod = 6,
    /// Blocked because the current active input type is not allowed.
    BlockedByInputType = 7,
    /// Blocked because the current app type is not supported.
    BlockedByAppType = 8,
    /// Blocked because the current form factor is not supported.
    BlockedByInvalidFormFactor = 9,
    /// Blocked because the user is not connected to the internet.
    BlockedByNetworkStatus = 10,
    /// Blocked because the user is not in a supported country.
    BlockedByUnsupportedRegion = 11,
    /// Blocked because the user does not have the capability (age, account
    /// type) to use the feature.
    BlockedByUnsupportedCapability = 12,
    /// Blocked because the capability value has not been fetched and
    /// determined yet.
    BlockedByUnknownCapability = 13,
    /// Blocked because there is a policy that disables the feature.
    BlockedByPolicy = 14,
}
