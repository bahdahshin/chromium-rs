// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/enclave/metrics.h` and `.cc`: the enclave event histogram.

use chromeos_ash_s8::uma::uma_histogram_enumeration;

/// `device::enclave::Event`: the events that are recorded to the enclave
/// histogram. The values are recorded as they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Event {
    /// `kOnboarding`.
    Onboarding = 0,
    /// `kOnboardingRejected`.
    OnboardingRejected = 1,
    /// `kOnboardingAccepted`.
    OnboardingAccepted = 2,
    /// `kRecoveryShown`.
    RecoveryShown = 3,
    /// `kRecoverySuccessful`.
    RecoverySuccessful = 4,
    /// `kGetAssertion`.
    GetAssertion = 5,
    /// `kMakeCredential`.
    MakeCredential = 6,
    /// `kMakeCredentialPriorityShown`.
    MakeCredentialPriorityShown = 7,
    /// `kMakeCredentialPriorityDeclined`.
    MakeCredentialPriorityDeclined = 8,
    /// `kICloudRecoverySuccessful`.
    ICloudRecoverySuccessful = 9,
    /// `kDownloadAccountStateTimeout`.
    DownloadAccountStateTimeout = 10,
    /// `kEnclaveReauthNeeded`.
    EnclaveReauthNeeded = 11,
    /// `kLoadingTimeout`.
    LoadingTimeout = 12,
}

impl Event {
    /// `kMaxValue`: the last event.
    pub const MAX_VALUE: Event = Event::LoadingTimeout;
}

/// `device::enclave::RecordEvent`: records `event` in the
/// `WebAuthentication.EnclaveEvent` histogram.
pub fn record_event(event: Event) {
    uma_histogram_enumeration("WebAuthentication.EnclaveEvent", i64::from(event as i32));
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromeos_ash_s8::uma::histograms;

    #[test]
    fn record_event_records_the_enumerator() {
        record_event(Event::GetAssertion);
        record_event(Event::LoadingTimeout);
        let histograms = histograms();
        assert_eq!(histograms.count("WebAuthentication.EnclaveEvent", 5), 1);
        assert_eq!(histograms.count("WebAuthentication.EnclaveEvent", 12), 1);
        assert_eq!(histograms.total("WebAuthentication.EnclaveEvent"), 2);
        assert_eq!(Event::MAX_VALUE as i32, 12);
    }
}
