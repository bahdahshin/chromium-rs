// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/lobster/lobster_metrics_state_enums.h`.

/// `ash::LobsterMetricState`: the states that are logged to UMA. The values
/// are persisted to logs, so they must not be renumbered or reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LobsterMetricState {
    /// Recorded when the feature can be shown, or is blocked but has the
    /// potential to be shown.
    ShownOpportunity = 0,
    /// Recorded when the feature is blocked.
    Blocked = 1,
    /// Recorded when the right click menu trigger is shown to the user.
    RightClickTriggerImpression = 2,
    /// Recorded when the right click menu trigger is fired by the user.
    RightClickTriggerFired = 3,
    /// Recorded when the right click menu trigger is fired, but the user has
    /// not consented to use the feature.
    RightClickTriggerNeedsConsent = 4,
    /// Recorded when the Quick Insert trigger is shown to the user.
    QuickInsertTriggerImpression = 5,
    /// Recorded when the Quick Insert trigger is fired by the user.
    QuickInsertTriggerFired = 6,
    /// Recorded when the Quick Insert trigger is fired, but the user has not
    /// consented to use the feature.
    QuickInsertTriggerNeedsConsent = 7,
    /// Recorded when the consent screen is shown after a trigger fired.
    ConsentScreenImpression = 8,
    /// Recorded when the user approves their consent.
    ConsentAccepted = 9,
    /// Recorded when the user rejects their consent.
    ConsentRejected = 10,
    /// Recorded when the Lobster UI is shown with the freeform input ready.
    QueryPageImpression = 11,
    /// Recorded when a request is made to generate the initial candidates.
    /// This is not recorded for the "generate more" button.
    RequestInitialCandidates = 12,
    /// Recorded when the initial candidates request succeeds.
    RequestInitialCandidatesSuccess = 13,
    /// Recorded when the initial candidates request returns an error.
    RequestInitialCandidatesError = 14,
    /// Recorded when the Lobster UI is shown with results for the first time.
    InitialCandidatesImpression = 15,
    /// Recorded when the user asks for more candidates.
    RequestMoreCandidates = 16,
    /// Recorded when the request for more candidates succeeds.
    RequestMoreCandidatesSuccess = 17,
    /// Recorded when the request for more candidates returns an error.
    RequestMoreCandidatesError = 18,
    /// Recorded when more candidates are generated and shown to the user.
    MoreCandidatesAppended = 19,
    /// Recorded when a user triggers a download of a candidate image.
    CandidateDownload = 20,
    /// Recorded when a candidate image downloads after the user asked for it.
    CandidateDownloadSuccess = 21,
    /// Recorded when a candidate image fails to download after the user asked.
    CandidateDownloadError = 22,
    /// Recorded when the user ends the session by downloading an image.
    CommitAsDownload = 23,
    /// Recorded when the user ends the session by downloading an image, and
    /// the download succeeds.
    CommitAsDownloadSuccess = 24,
    /// Recorded when the user ends the session by downloading an image, and
    /// the download fails.
    CommitAsDownloadError = 25,
    /// Recorded when the user ends the session by inserting an image.
    CommitAsInsert = 26,
    /// Recorded when the user ends the session by inserting an image, and the
    /// insertion succeeds.
    CommitAsInsertSuccess = 27,
    /// Recorded when the user ends the session by inserting an image, and the
    /// insertion fails.
    CommitAsInsertError = 28,
    /// Recorded when the user presses the thumbs up button of a candidate.
    FeedbackThumbsUp = 29,
    /// Recorded when the user presses the thumbs down button of a candidate.
    FeedbackThumbsDown = 30,
    /// Recorded when the feature is blocked by invalid consent.
    BlockedByConsent = 31,
    /// Recorded when the feature is blocked by invalid account capabilities.
    BlockedByAccountCapabilities = 32,
    /// Recorded when the feature is blocked by an invalid account type.
    BlockedByAccountType = 33,
    /// Recorded when the feature is blocked by geolocation restrictions.
    BlockedByGeolocation = 34,
    /// Recorded when the feature is blocked by an invalid input field.
    BlockedByInputField = 35,
    /// Recorded when the feature is blocked by user settings.
    BlockedBySettings = 36,
    /// Recorded when the feature is blocked by a lack of internet connection.
    BlockedByInternetConnection = 37,
    /// Recorded when the feature is blocked by an invalid input method.
    BlockedByInputMethod = 38,
    /// Recorded when the feature is blocked by feature flag restrictions.
    BlockedByFeatureFlags = 39,
    /// Recorded when the feature is blocked by unsupported hardware.
    BlockedByHardware = 40,
    /// Recorded when the feature is blocked in Kiosk mode.
    BlockedByKioskMode = 41,
    /// Recorded when the feature is blocked in an unsupported form factor,
    /// such as tablet mode.
    BlockedByFormFactor = 42,
    /// Recorded when the feature is blocked by policy.
    BlockedByPolicy = 43,
}

impl LobsterMetricState {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::BlockedByPolicy;
}
