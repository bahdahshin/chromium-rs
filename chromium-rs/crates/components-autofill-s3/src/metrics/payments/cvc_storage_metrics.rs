// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/metrics/payments/cvc_storage_metrics.h`
//! and `.cc`.

use chromium_base::metrics::Histograms;

/// Records whether CVC storage was enabled at startup, in
/// `Autofill.PaymentMethods.CvcStorageIsEnabled.Startup`.
pub fn log_is_autofill_payments_cvc_storage_enabled_at_startup(
    histograms: &Histograms,
    enabled: bool,
) {
    histograms.record(
        "Autofill.PaymentMethods.CvcStorageIsEnabled.Startup",
        i64::from(enabled),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_the_flag_as_a_boolean() {
        let histograms = Histograms::default();
        log_is_autofill_payments_cvc_storage_enabled_at_startup(&histograms, true);
        log_is_autofill_payments_cvc_storage_enabled_at_startup(&histograms, false);
        assert_eq!(
            histograms.samples("Autofill.PaymentMethods.CvcStorageIsEnabled.Startup"),
            vec![1, 0]
        );
    }
}
