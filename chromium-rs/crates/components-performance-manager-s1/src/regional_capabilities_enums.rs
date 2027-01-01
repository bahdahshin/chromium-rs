// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/regional_capabilities/enums.h`. The header has no
//! `.cc` file. The discriminants are the C++ values, and the deprecated
//! values 1 and 4 are left out, as in C++.

/// `SearchEngineChoiceScreenConditions`: why the search engine choice screen
/// is, or is not, shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum SearchEngineChoiceScreenConditions {
    /// The user has a custom search engine set.
    HasCustomSearchEngine = 0,
    /// The user is not in the regional scope.
    NotInRegionalScope = 2,
    /// A policy sets the default search engine or disables search altogether.
    ControlledByPolicy = 3,
    /// An extension controls the default search engine.
    ExtensionControlled = 5,
    /// The user is eligible to see the screen at the next opportunity.
    Eligible = 6,
    /// The choice has already been completed.
    AlreadyCompleted = 7,
    /// The browser type is unsupported.
    UnsupportedBrowserType = 8,
    /// The feature can't run, it is disabled by local or remote configuration.
    FeatureSuppressed = 9,
    /// Some other dialog is showing and interfering with the choice one.
    SuppressedByOtherDialog = 10,
    /// The browser window can't fit the dialog's smallest variant.
    BrowserWindowTooSmall = 11,
    /// The user has a distribution custom search engine set as default.
    HasDistributionCustomSearchEngine = 12,
    /// The user has an unknown prepopulated search engine set as default.
    HasRemovedPrepopulatedSearchEngine = 13,
    /// The user does not have Google as the default search engine.
    HasNonGoogleSearchEngine = 14,
    /// The application was started via an external intent and the dialog was
    /// skipped.
    AppStartedByExternalIntent = 15,
    /// The browser attempting to show the choice screen is already showing one.
    AlreadyBeingShown = 16,
    /// The user made the choice in the guest session and saved it.
    UsingPersistedGuestSessionChoice = 17,
    /// The user's current location is not compatible with the regional scope.
    IncompatibleCurrentLocation = 18,
    /// The user is not eligible because of their account capabilities.
    AccountNotEligible = 19,
    /// The choice screen must not be shown on the UI surface that triggered it.
    IneligibleSurface = 20,
    /// The user is not eligible because of their management status.
    Managed = 21,
    /// The profile is eligible because the choice was imported by restore.
    EligibleForRestore = 22,
    /// The prepopulated engine set as default is not highlightable.
    HasNonHighlightablePrepopulatedSearchEngine = 23,
    /// The user's current location is unknown or invalid.
    UnavailableCurrentLocation = 24,
    /// The choice has already been completed on another device and imported.
    AlreadyCompletedImported = 25,
}

impl SearchEngineChoiceScreenConditions {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::AlreadyCompletedImported;
}
