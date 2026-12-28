// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/attestation/attestation_flow_status_reporter.{h,cc}`.

use chromium_base::metrics::Histograms;

/// `kAttestationFlowStatusName`.
pub const ATTESTATION_FLOW_STATUS_NAME: &str = "ChromeOS.Attestation.AttestationFlowStatus";
/// `kAttestationFlowStatusMaxValue`: one more than the largest value, 6 flags.
pub const ATTESTATION_FLOW_STATUS_MAX_VALUE: i64 = 1 << 6;

/// `AttestationFlowStatusReporter`. It records one UMA sample when it is
/// dropped, as the C++ destructor does. The histogram sink is passed in, where
/// C++ uses the global histogram functions.
#[derive(Debug)]
pub struct AttestationFlowStatusReporter {
    histograms: Histograms,
    /// Set by `on_has_proxy`.
    has_proxy: Option<bool>,
    /// Set by `on_is_system_proxy_available`.
    is_system_proxy_available: Option<bool>,
    /// Set and unset by `on_default_flow_status`.
    does_default_flow_succeed: Option<bool>,
    /// Set and unset by `on_fallback_flow_status`.
    does_fallback_flow_succeed: Option<bool>,
}

impl AttestationFlowStatusReporter {
    /// Creates a reporter that records into `histograms`.
    pub fn new(histograms: Histograms) -> Self {
        Self {
            histograms,
            has_proxy: None,
            is_system_proxy_available: None,
            does_default_flow_succeed: None,
            does_fallback_flow_succeed: None,
        }
    }

    /// `OnHasProxy`: called when there is a proxy used to communicate with the
    /// CA server.
    pub fn on_has_proxy(&mut self, has_proxy: bool) {
        self.has_proxy = Some(has_proxy);
    }

    /// `OnIsSystemProxyAvailable`.
    pub fn on_is_system_proxy_available(&mut self, is_system_proxy_available: bool) {
        self.is_system_proxy_available = Some(is_system_proxy_available);
    }

    /// `OnDefaultFlowStatus`: the status returned by the default flow.
    pub fn on_default_flow_status(&mut self, success: bool) {
        self.does_default_flow_succeed = Some(success);
    }

    /// `OnFallbackFlowStatus`: the status returned by the fallback flow.
    pub fn on_fallback_flow_status(&mut self, success: bool) {
        self.does_fallback_flow_succeed = Some(success);
    }

    /// `Report`: encodes the recorded parameters into one UMA value and records it.
    fn report(&self) {
        let (Some(has_proxy), Some(is_system_proxy_available)) =
            (self.has_proxy, self.is_system_proxy_available)
        else {
            // LOG(WARNING): missing proxy info.
            return;
        };
        let does_run_default_flow = self.does_default_flow_succeed.is_some();
        let does_run_fallback_flow = self.does_fallback_flow_succeed.is_some();
        // LOG(WARNING) when neither flow has run; reporting still goes on.
        let does_default_flow_succeed = self.does_default_flow_succeed == Some(true);
        let does_fallback_flow_succeed = self.does_fallback_flow_succeed == Some(true);

        let mut value: i64 = 0;
        for flag in [
            has_proxy,
            is_system_proxy_available,
            does_run_default_flow,
            does_default_flow_succeed,
            does_run_fallback_flow,
            does_fallback_flow_succeed,
        ] {
            value = (value << 1) | i64::from(flag);
        }
        self.histograms.record(ATTESTATION_FLOW_STATUS_NAME, value);
    }
}

impl Drop for AttestationFlowStatusReporter {
    fn drop(&mut self) {
        self.report();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The valid entries, as in the C++ test: at least one flow runs, and a flow
    /// that reports success has run.
    fn is_valid_entry(entry: i64) -> bool {
        let entry = entry & 0b1111;
        if entry & 0b1010 == 0 {
            return false;
        }
        if entry & 0b11 == 0b01 {
            return false;
        }
        if (entry >> 2) & 0b11 == 0b01 {
            return false;
        }
        true
    }

    #[test]
    fn all_valid_combinations() {
        for i in 0..(1i64 << 6) {
            let expected_entry = i;
            if !is_valid_entry(expected_entry) {
                continue;
            }
            let histograms = Histograms::default();
            {
                let mut reporter = AttestationFlowStatusReporter::new(histograms.clone());
                reporter.on_has_proxy(expected_entry & (1 << 5) != 0);
                reporter.on_is_system_proxy_available(expected_entry & (1 << 4) != 0);
                if expected_entry & (1 << 3) != 0 {
                    reporter.on_default_flow_status(expected_entry & (1 << 2) != 0);
                }
                if expected_entry & (1 << 1) != 0 {
                    reporter.on_fallback_flow_status(expected_entry & 1 != 0);
                }
            }
            assert_eq!(
                histograms.samples(ATTESTATION_FLOW_STATUS_NAME),
                vec![expected_entry]
            );
        }
    }
}
