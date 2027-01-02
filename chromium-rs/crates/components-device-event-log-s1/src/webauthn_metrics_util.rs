// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webauthn/core/browser/webauthn_metrics_util.{h,cc}`:
//! the UMA enums of the WebAuthn metrics and the functions that record them.
//!
//! The C++ functions record to the global UMA system. Here each function takes
//! the [`Histograms`] stand-in that it records to, and records the value that
//! the C++ records.

use chromium_base::metrics::Histograms;

use crate::webauthn_request_outcome_enums::CredentialRequestResult;

/// `webauthn::metrics::GPMMakeCredentialEvents`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum GpmMakeCredentialEvents {
    Started = 0,
    Success = 1,
    Failure = 2,
}

impl GpmMakeCredentialEvents {
    /// `kMaxValue`.
    pub const MAX_VALUE: GpmMakeCredentialEvents = GpmMakeCredentialEvents::Failure;
}

/// `webauthn::metrics::GPMGetAssertionEvents`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum GpmGetAssertionEvents {
    Started = 0,
    Success = 1,
    Failure = 2,
}

impl GpmGetAssertionEvents {
    /// `kMaxValue`.
    pub const MAX_VALUE: GpmGetAssertionEvents = GpmGetAssertionEvents::Failure;
}

/// `webauthn::metrics::PasskeyUpgradeResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PasskeyUpgradeResult {
    Success = 0,
    GpmDisabled = 1,
    OptOut = 2,
    EnclaveNotInitialized = 3,
    PasswordStoreError = 4,
    NoMatchingPassword = 5,
    NoRecentlyUsedPassword = 6,
    EnclaveError = 7,
    SecurityDomainStateStale = 8,
    OffTheRecord = 9,
}

impl PasskeyUpgradeResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: PasskeyUpgradeResult = PasskeyUpgradeResult::OffTheRecord;
}

/// `kPasskeyCountMax` of `RecordConditionalUiPasskeyCount`: the exclusive
/// maximum of the exact linear histogram. A sample from it on goes to the
/// overflow bucket, whose value is this bound.
const PASSKEY_COUNT_EXCLUSIVE_MAX: i64 = 10;

/// `RecordConditionalUiPasskeyCount`: records the number of passkeys that are
/// available for a Conditional UI request. The C++ histogram
/// (`UmaHistogramExactLinear` with exclusive maximum 10) keeps the exact count
/// below 10, and puts 10 and more into the overflow bucket, which is the bucket
/// of the value 10. The sample is therefore capped at 10.
pub fn record_conditional_ui_passkey_count(histograms: &Histograms, passkey_count: i32) {
    let sample = i64::from(passkey_count).min(PASSKEY_COUNT_EXCLUSIVE_MAX);
    histograms.record("WebAuthentication.ConditionalUiPasskeyCount", sample);
}

/// `RecordGPMMakeCredentialEvent`.
pub fn record_gpm_make_credential_event(histograms: &Histograms, event: GpmMakeCredentialEvents) {
    histograms.record("WebAuthentication.GPM.MakeCredential", event as i32 as i64);
}

/// `RecordGPMGetAssertionEvent`.
pub fn record_gpm_get_assertion_event(histograms: &Histograms, event: GpmGetAssertionEvents) {
    histograms.record("WebAuthentication.GPM.GetAssertion", event as i32 as i64);
}

/// `RecordPasskeyUpgradeResultHistogram`.
pub fn record_passkey_upgrade_result_histogram(
    histograms: &Histograms,
    result: PasskeyUpgradeResult,
) {
    histograms.record(
        "WebAuthentication.AutomaticPasskeyUpgrade.Result",
        result as i32 as i64,
    );
}

/// `RecordGetAssertionResult`.
pub fn record_get_assertion_result(histograms: &Histograms, result: CredentialRequestResult) {
    histograms.record(
        "WebAuthentication.GetAssertion.Result",
        result as i32 as i64,
    );
}

/// `RecordMakeCredentialResult`.
pub fn record_make_credential_result(histograms: &Histograms, result: CredentialRequestResult) {
    histograms.record(
        "WebAuthentication.MakeCredential.Result",
        result as i32 as i64,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_conditional_ui_passkey_count_records_the_count() {
        let histograms = Histograms::default();
        record_conditional_ui_passkey_count(&histograms, 3);
        record_conditional_ui_passkey_count(&histograms, 10);
        assert_eq!(
            vec![3, 10],
            histograms.samples("WebAuthentication.ConditionalUiPasskeyCount")
        );
    }

    #[test]
    fn record_conditional_ui_passkey_count_caps_at_the_overflow_bucket() {
        // The C++ overflow bucket of UmaHistogramExactLinear(.., 10) holds 10
        // and every larger count. The stand-in records its value, 10.
        let histograms = Histograms::default();
        record_conditional_ui_passkey_count(&histograms, 9);
        record_conditional_ui_passkey_count(&histograms, 11);
        record_conditional_ui_passkey_count(&histograms, i32::MAX);
        assert_eq!(
            vec![9, 10, 10],
            histograms.samples("WebAuthentication.ConditionalUiPasskeyCount")
        );
    }

    #[test]
    fn record_gpm_events() {
        let histograms = Histograms::default();
        record_gpm_make_credential_event(&histograms, GpmMakeCredentialEvents::Started);
        record_gpm_make_credential_event(&histograms, GpmMakeCredentialEvents::Failure);
        record_gpm_get_assertion_event(&histograms, GpmGetAssertionEvents::Success);
        assert_eq!(
            vec![0, 2],
            histograms.samples("WebAuthentication.GPM.MakeCredential")
        );
        assert_eq!(
            vec![1],
            histograms.samples("WebAuthentication.GPM.GetAssertion")
        );
    }

    #[test]
    fn record_passkey_upgrade_result() {
        let histograms = Histograms::default();
        record_passkey_upgrade_result_histogram(&histograms, PasskeyUpgradeResult::OffTheRecord);
        assert_eq!(
            vec![9],
            histograms.samples("WebAuthentication.AutomaticPasskeyUpgrade.Result")
        );
    }

    #[test]
    fn record_credential_request_results() {
        let histograms = Histograms::default();
        record_get_assertion_result(&histograms, CredentialRequestResult::TouchIdError);
        record_make_credential_result(&histograms, CredentialRequestResult::IosPassthroughError);
        assert_eq!(
            vec![5],
            histograms.samples("WebAuthentication.GetAssertion.Result")
        );
        assert_eq!(
            vec![30],
            histograms.samples("WebAuthentication.MakeCredential.Result")
        );
    }

    #[test]
    fn max_values() {
        assert_eq!(2, GpmMakeCredentialEvents::MAX_VALUE as i32);
        assert_eq!(2, GpmGetAssertionEvents::MAX_VALUE as i32);
        assert_eq!(9, PasskeyUpgradeResult::MAX_VALUE as i32);
    }
}
