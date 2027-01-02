// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `metrics::BluetoothMetricsProvider`, from
//! `chrome/browser/metrics/bluetooth_metrics_provider.{h,cc}`.

use chromium_base::metrics::Histograms;
use components_metrics_s1::metrics_provider::MetricsProvider;

/// `metrics::BluetoothStackName`. The values are recorded in the
/// `Bluetooth.StackName` histogram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BluetoothStackName {
    BlueZ = 0,
    Floss = 1,
    Unknown = 2,
}

impl BluetoothStackName {
    /// `BluetoothStackName::kMaxValue`, which is `kUnknown`.
    pub const MAX_VALUE: BluetoothStackName = BluetoothStackName::Unknown;
}

/// `metrics::BluetoothMetricsProvider`.
pub struct BluetoothMetricsProvider {
    emitted: bool,
    histograms: Histograms,
    /// Returns `floss::features::IsFlossEnabled()`, which is read when the
    /// histograms are provided.
    is_floss_enabled: Box<dyn Fn() -> bool>,
}

impl BluetoothMetricsProvider {
    /// `BluetoothMetricsProvider()`. `histograms` receives the samples and
    /// `is_floss_enabled` stands in for `IsFlossEnabled()`.
    pub fn new(histograms: Histograms, is_floss_enabled: Box<dyn Fn() -> bool>) -> Self {
        Self {
            emitted: false,
            histograms,
            is_floss_enabled,
        }
    }
}

impl MetricsProvider for BluetoothMetricsProvider {
    fn emitted(&self) -> bool {
        self.emitted
    }

    fn set_emitted(&mut self, emitted: bool) {
        self.emitted = emitted;
    }

    /// `ProvideHistograms()`: records the stack name and returns true.
    fn provide_histograms(&mut self) -> bool {
        let stack = if (self.is_floss_enabled)() {
            BluetoothStackName::Floss
        } else {
            BluetoothStackName::BlueZ
        };
        self.histograms.record("Bluetooth.StackName", stack as i64);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_bluez_when_floss_is_off() {
        let histograms = Histograms::default();
        let mut provider = BluetoothMetricsProvider::new(histograms.clone(), Box::new(|| false));
        assert!(provider.provide_histograms());
        assert_eq!(histograms.samples("Bluetooth.StackName"), vec![0]);
    }

    #[test]
    fn records_floss_when_floss_is_on() {
        let histograms = Histograms::default();
        let mut provider = BluetoothMetricsProvider::new(histograms.clone(), Box::new(|| true));
        assert!(provider.provide_histograms());
        assert_eq!(histograms.samples("Bluetooth.StackName"), vec![1]);
    }

    #[test]
    fn max_value_is_unknown() {
        assert_eq!(BluetoothStackName::MAX_VALUE as i64, 2);
        assert_eq!(BluetoothStackName::Unknown as i64, 2);
    }

    #[test]
    fn emitted_flag_is_kept() {
        let mut provider = BluetoothMetricsProvider::new(Histograms::default(), Box::new(|| false));
        assert!(!provider.emitted());
        provider.set_emitted(true);
        assert!(provider.emitted());
    }
}
