// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Secure Payment Confirmation UMA metrics, from
//! `components/payments/core/secure_payment_confirmation_metrics.h` and `.cc`.
//!
//! The C++ `base::UmaHistogram*` functions are global. Here each recording
//! function takes the [`Histograms`] to record into.

use chromium_base::metrics::Histograms;

/// C++ `SecurePaymentConfirmationEnrollSystemPromptResult`. The values are
/// persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum SecurePaymentConfirmationEnrollSystemPromptResult {
    Canceled = 0,
    Accepted = 1,
}

impl SecurePaymentConfirmationEnrollSystemPromptResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Accepted;
}

/// C++ `SecurePaymentConfirmationBrowserBoundKeyDeviceResult`. The values are
/// persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum SecurePaymentConfirmationBrowserBoundKeyDeviceResult {
    SuccessWithDeviceHardware = 0,
    SuccessWithoutDeviceHardware = 1,
    FailureWithDeviceHardware = 2,
    FailureWithoutDeviceHardware = 3,
}

impl SecurePaymentConfirmationBrowserBoundKeyDeviceResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::FailureWithoutDeviceHardware;
}

/// C++ `SecurePaymentConfirmationBrowserBoundKeyInclusionResult`. The values
/// are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum SecurePaymentConfirmationBrowserBoundKeyInclusionResult {
    IncludedNew = 0,
    IncludedExisting = 1,
    NotIncludedWithDeviceHardware = 2,
    NotIncludedWithoutDeviceHardware = 3,
}

impl SecurePaymentConfirmationBrowserBoundKeyInclusionResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::NotIncludedWithoutDeviceHardware;
}

/// C++ `SecurePaymentConfirmationLocaleOutcome`. Its histogram is defined in
/// `tools/metrics/histograms/metadata/payment/enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum SecurePaymentConfirmationLocaleOutcome {
    LocaleNotProvided = 0,
    Match = 1,
    NoMatch = 2,
}

impl SecurePaymentConfirmationLocaleOutcome {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::NoMatch;
}

/// Histogram for the result of the enrollment system prompt.
pub const ENROLL_SYSTEM_PROMPT_RESULT_HISTOGRAM: &str =
    "PaymentRequest.SecurePaymentConfirmation.Funnel.EnrollSystemPromptResult";
/// Histogram for the inclusion of a browser bound key in a request.
pub const BROWSER_BOUND_KEY_INCLUSION_HISTOGRAM: &str =
    "PaymentRequest.SecurePaymentConfirmation.BrowserBoundKeyInclusion";
/// Histogram for the creation of a browser bound key in the key store.
pub const BROWSER_BOUND_KEY_CREATE_HISTOGRAM: &str =
    "PaymentRequest.SecurePaymentConfirmation.BrowserBoundKeyStoreCreate";
/// Histogram for the retrieval of a browser bound key from the key store.
pub const BROWSER_BOUND_KEY_RETRIEVE_HISTOGRAM: &str =
    "PaymentRequest.SecurePaymentConfirmation.BrowserBoundKeyStoreRetrieve";
/// Histogram for the metadata update of a browser bound key.
pub const BROWSER_BOUND_KEY_METADATA_UPDATE_HISTOGRAM: &str =
    "PaymentRequest.SecurePaymentConfirmation.BrowserBoundKeyMetadataUpdate";
/// Histogram for whether the OS credential store has more credentials.
pub const OS_STORE_UPLIFT_HISTOGRAM: &str =
    "PaymentRequest.SecurePaymentConfirmation.CredentialFinder.OSStoreUplift";
/// Histogram for whether the web database has orphaned credentials.
pub const WEB_DATABASE_HAS_ORPHANED_CREDENTIALS_HISTOGRAM: &str =
    "PaymentRequest.SecurePaymentConfirmation.CredentialFinder.WebDatabaseHasOrphanedCredentials";

/// C++ `RecordEnrollSystemPromptResult`.
pub fn record_enroll_system_prompt_result(
    histograms: &Histograms,
    result: SecurePaymentConfirmationEnrollSystemPromptResult,
) {
    histograms.record(ENROLL_SYSTEM_PROMPT_RESULT_HISTOGRAM, result as i64);
}

/// C++ `RecordBrowserBoundKeyInclusion`.
pub fn record_browser_bound_key_inclusion(
    histograms: &Histograms,
    result: SecurePaymentConfirmationBrowserBoundKeyInclusionResult,
) {
    histograms.record(BROWSER_BOUND_KEY_INCLUSION_HISTOGRAM, result as i64);
}

/// C++ `RecordBrowserBoundKeyCreation`.
pub fn record_browser_bound_key_creation(
    histograms: &Histograms,
    result: SecurePaymentConfirmationBrowserBoundKeyDeviceResult,
) {
    histograms.record(BROWSER_BOUND_KEY_CREATE_HISTOGRAM, result as i64);
}

/// C++ `RecordBrowserBoundKeyRetrieval`.
pub fn record_browser_bound_key_retrieval(
    histograms: &Histograms,
    result: SecurePaymentConfirmationBrowserBoundKeyDeviceResult,
) {
    histograms.record(BROWSER_BOUND_KEY_RETRIEVE_HISTOGRAM, result as i64);
}

/// C++ `RecordBrowserBoundKeyMetadataUpdated`.
pub fn record_browser_bound_key_metadata_updated(histograms: &Histograms, success: bool) {
    histograms.record(
        BROWSER_BOUND_KEY_METADATA_UPDATE_HISTOGRAM,
        i64::from(success),
    );
}

/// C++ `RecordOSStoreUplift`.
pub fn record_os_store_uplift(histograms: &Histograms, has_uplift: bool) {
    histograms.record(OS_STORE_UPLIFT_HISTOGRAM, i64::from(has_uplift));
}

/// C++ `RecordWebDatabaseHasOrphanedCredentials`.
pub fn record_web_database_has_orphaned_credentials(
    histograms: &Histograms,
    has_orphaned_credentials: bool,
) {
    histograms.record(
        WEB_DATABASE_HAS_ORPHANED_CREDENTIALS_HISTOGRAM,
        i64::from(has_orphaned_credentials),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_enum_values() {
        let histograms = Histograms::default();
        record_enroll_system_prompt_result(
            &histograms,
            SecurePaymentConfirmationEnrollSystemPromptResult::Accepted,
        );
        assert_eq!(
            vec![1],
            histograms.samples(ENROLL_SYSTEM_PROMPT_RESULT_HISTOGRAM)
        );
        record_browser_bound_key_creation(
            &histograms,
            SecurePaymentConfirmationBrowserBoundKeyDeviceResult::FailureWithoutDeviceHardware,
        );
        assert_eq!(
            vec![3],
            histograms.samples(BROWSER_BOUND_KEY_CREATE_HISTOGRAM)
        );
        record_browser_bound_key_retrieval(
            &histograms,
            SecurePaymentConfirmationBrowserBoundKeyDeviceResult::SuccessWithDeviceHardware,
        );
        assert_eq!(
            vec![0],
            histograms.samples(BROWSER_BOUND_KEY_RETRIEVE_HISTOGRAM)
        );
        record_browser_bound_key_inclusion(
            &histograms,
            SecurePaymentConfirmationBrowserBoundKeyInclusionResult::IncludedExisting,
        );
        assert_eq!(
            vec![1],
            histograms.samples(BROWSER_BOUND_KEY_INCLUSION_HISTOGRAM)
        );
    }

    #[test]
    fn records_booleans() {
        let histograms = Histograms::default();
        record_browser_bound_key_metadata_updated(&histograms, false);
        record_os_store_uplift(&histograms, true);
        record_web_database_has_orphaned_credentials(&histograms, true);
        assert_eq!(
            vec![0],
            histograms.samples(BROWSER_BOUND_KEY_METADATA_UPDATE_HISTOGRAM)
        );
        assert_eq!(vec![1], histograms.samples(OS_STORE_UPLIFT_HISTOGRAM));
        assert_eq!(
            vec![1],
            histograms.samples(WEB_DATABASE_HAS_ORPHANED_CREDENTIALS_HISTOGRAM)
        );
    }

    #[test]
    fn max_values() {
        assert_eq!(
            1,
            SecurePaymentConfirmationEnrollSystemPromptResult::MAX_VALUE as i64
        );
        assert_eq!(
            3,
            SecurePaymentConfirmationBrowserBoundKeyDeviceResult::MAX_VALUE as i64
        );
        assert_eq!(
            3,
            SecurePaymentConfirmationBrowserBoundKeyInclusionResult::MAX_VALUE as i64
        );
        assert_eq!(2, SecurePaymentConfirmationLocaleOutcome::MAX_VALUE as i64);
    }
}
