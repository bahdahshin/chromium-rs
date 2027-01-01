// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Histogram names and values of the enterprise signals disclaimer.
//!
//! Port of `chrome/browser/enterprise/signin/signals_disclaimer_metrics.h`.
//! The enum values are the numbers that are recorded; `MAX_VALUE` is the
//! C++ `kMaxValue` bucket.

/// `kEnterpriseSignalsDisclaimerModalShown`.
pub const ENTERPRISE_SIGNALS_DISCLAIMER_MODAL_SHOWN: &str =
    "Enterprise.SignalsDisclaimer.Modal.Shown";

/// `EnterpriseSignalsDisclaimerConsentStatus`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum EnterpriseSignalsDisclaimerConsentStatus {
    /// `kConsented`.
    Consented = 0,
    /// `kMissingConsentManagementNotAccepted`.
    MissingConsentManagementNotAccepted = 1,
    /// `kMissingConsentFirstRunDisabled`.
    MissingConsentFirstRunDisabled = 2,
    /// `kMissingConsentNonNormalWindowOnly`.
    MissingConsentNonNormalWindowOnly = 3,
    /// `kMissingConsentUnexpected`.
    MissingConsentUnexpected = 4,
}

impl EnterpriseSignalsDisclaimerConsentStatus {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::MissingConsentUnexpected;
}

/// `kEnterpriseSignalsDisclaimerConsentStatus`: the histogram name.
pub const ENTERPRISE_SIGNALS_DISCLAIMER_CONSENT_STATUS: &str =
    "Enterprise.SignalsDisclaimer.ConsentStatus";

/// `EnterpriseSignalsDisclaimerNotShownReason`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum EnterpriseSignalsDisclaimerNotShownReason {
    /// `kTabsNotReady`.
    TabsNotReady = 0,
    /// `kProfileCreationInProgress`.
    ProfileCreationInProgress = 1,
    /// `kOtherModalDialogShown`.
    OtherModalDialogShown = 2,
}

impl EnterpriseSignalsDisclaimerNotShownReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::OtherModalDialogShown;
}

/// `kEnterpriseSignalsDisclaimerNotShownReason`: the histogram name.
pub const ENTERPRISE_SIGNALS_DISCLAIMER_NOT_SHOWN_REASON: &str =
    "Enterprise.SignalsDisclaimer.NotShownReason";

/// `EnterpriseSignalsDisclaimerModalResult`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum EnterpriseSignalsDisclaimerModalResult {
    /// `kAccepted`.
    Accepted = 0,
    /// `kDeclined`.
    Declined = 1,
    /// `kDismissedByAnotherWindow`.
    DismissedByAnotherWindow = 2,
    /// `kDismissedWithoutExplicitUserAction`.
    DismissedWithoutExplicitUserAction = 3,
}

impl EnterpriseSignalsDisclaimerModalResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::DismissedWithoutExplicitUserAction;
}

/// `kEnterpriseSignalsDisclaimerModalResult`: the histogram name.
pub const ENTERPRISE_SIGNALS_DISCLAIMER_MODAL_RESULT: &str =
    "Enterprise.SignalsDisclaimer.Modal.Result";

/// `kEnterpriseSignalsDisclaimerModalLearnMoreClicked`.
pub const ENTERPRISE_SIGNALS_DISCLAIMER_MODAL_LEARN_MORE_CLICKED: &str =
    "Enterprise.SignalsDisclaimer.Modal.LearnMoreClicked";

/// `kEnterpriseSignalsDisclaimerProfilePickerShown`.
pub const ENTERPRISE_SIGNALS_DISCLAIMER_PROFILE_PICKER_SHOWN: &str =
    "Enterprise.SignalsDisclaimer.ProfilePicker.Shown";

/// `EnterpriseSignalsDisclaimerProfilePickerResult`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum EnterpriseSignalsDisclaimerProfilePickerResult {
    /// `kAccepted`.
    Accepted = 0,
    /// `kDeclined`.
    Declined = 1,
    /// `kProfilePickerClosed`.
    ProfilePickerClosed = 2,
    /// `kDismissedWithoutExplicitUserAction`.
    DismissedWithoutExplicitUserAction = 3,
}

impl EnterpriseSignalsDisclaimerProfilePickerResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::DismissedWithoutExplicitUserAction;
}

/// `kEnterpriseSignalsDisclaimerProfilePickerResult`: the histogram name.
pub const ENTERPRISE_SIGNALS_DISCLAIMER_PROFILE_PICKER_RESULT: &str =
    "Enterprise.SignalsDisclaimer.ProfilePicker.Result";

/// `kEnterpriseSignalsDisclaimerProfilePickerLearnMoreClicked`.
pub const ENTERPRISE_SIGNALS_DISCLAIMER_PROFILE_PICKER_LEARN_MORE_CLICKED: &str =
    "Enterprise.SignalsDisclaimer.ProfilePicker.LearnMoreClicked";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enum_values_are_the_recorded_buckets() {
        assert_eq!(
            EnterpriseSignalsDisclaimerConsentStatus::Consented as i32,
            0
        );
        assert_eq!(
            EnterpriseSignalsDisclaimerConsentStatus::MAX_VALUE as i32,
            4
        );
        assert_eq!(
            EnterpriseSignalsDisclaimerNotShownReason::OtherModalDialogShown as i32,
            2
        );
        assert_eq!(EnterpriseSignalsDisclaimerModalResult::Declined as i32, 1);
        assert_eq!(EnterpriseSignalsDisclaimerModalResult::MAX_VALUE as i32, 3);
        assert_eq!(
            EnterpriseSignalsDisclaimerProfilePickerResult::ProfilePickerClosed as i32,
            2
        );
        assert_eq!(
            EnterpriseSignalsDisclaimerProfilePickerResult::MAX_VALUE as i32,
            3
        );
    }

    #[test]
    fn histogram_names_are_the_recorded_names() {
        assert_eq!(
            ENTERPRISE_SIGNALS_DISCLAIMER_PROFILE_PICKER_LEARN_MORE_CLICKED,
            "Enterprise.SignalsDisclaimer.ProfilePicker.LearnMoreClicked"
        );
        assert_eq!(
            ENTERPRISE_SIGNALS_DISCLAIMER_CONSENT_STATUS,
            "Enterprise.SignalsDisclaimer.ConsentStatus"
        );
    }
}
