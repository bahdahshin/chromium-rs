// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Histograms of the diagnostics routines of the telemetry extension API.
//!
//! Port of `chrome/browser/chromeos/extensions/telemetry/api/diagnostics/diagnostics_api_metrics.{h,cc}`.
//!
//! The C++ tag is `ash::cros_healthd::mojom::RoutineArgument::Tag`, the tag of
//! the `RoutineArgument` union of `cros_healthd_routines.mojom`. Its generated
//! Rust module is not in `chromium-mojom`, so the tags are listed here in the
//! order of the union. The histograms are recorded into the [`Histograms`]
//! handle that the caller passes in.

use chromium_base::metrics::Histograms;

/// `RoutineArgument::Tag`: the kind of routine argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoutineArgumentTag {
    /// `kUnrecognizedArgument`.
    UnrecognizedArgument,
    /// `kMemory`.
    Memory,
    /// `kVolumeButton`.
    VolumeButton,
    /// `kFan`.
    Fan,
    /// `kAudioDriver`.
    AudioDriver,
    /// `kCpuStress`.
    CpuStress,
    /// `kUfsLifetime`.
    UfsLifetime,
    /// `kDiskRead`.
    DiskRead,
    /// `kCpuCache`.
    CpuCache,
    /// `kPrimeSearch`.
    PrimeSearch,
    /// `kLedLitUp`.
    LedLitUp,
    /// `kFloatingPoint`.
    FloatingPoint,
    /// `kBluetoothPower`.
    BluetoothPower,
    /// `kBluetoothDiscovery`.
    BluetoothDiscovery,
    /// `kBluetoothScanning`.
    BluetoothScanning,
    /// `kBluetoothPairing`.
    BluetoothPairing,
    /// `kCameraAvailability`.
    CameraAvailability,
    /// `kUrandom`.
    Urandom,
    /// `kNetworkBandwidth`.
    NetworkBandwidth,
    /// `kSensitiveSensor`.
    SensitiveSensor,
    /// `kCameraFrameAnalysis`.
    CameraFrameAnalysis,
    /// `kBatteryDischarge`.
    BatteryDischarge,
    /// `kKeyboardBacklight`.
    KeyboardBacklight,
}

/// `DiagnosticRoutineCategoryHistogramValue`: the bucket of a routine category.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum DiagnosticRoutineCategoryHistogramValue {
    /// `kUnknown`.
    Unknown = 0,
    /// `kMemory`.
    Memory = 1,
    /// `kVolumeButton`.
    VolumeButton = 2,
    /// `kFan`.
    Fan = 3,
    /// `kLedLitUp`.
    LedLitUp = 4,
    /// `kNetworkBandwidth`.
    NetworkBandwidth = 5,
    /// `kCameraFrameAnalysis`.
    CameraFrameAnalysis = 6,
    /// `kKeyboardBacklight`.
    KeyboardBacklight = 7,
}

impl DiagnosticRoutineCategoryHistogramValue {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::KeyboardBacklight;
}

/// `ConvertToHistogramValue`.
///
/// # Panics
///
/// Panics for the tags that have no histogram value, as the C++ `NOTREACHED()`
/// ends the process.
fn convert_to_histogram_value(tag: RoutineArgumentTag) -> DiagnosticRoutineCategoryHistogramValue {
    use DiagnosticRoutineCategoryHistogramValue as Value;
    match tag {
        RoutineArgumentTag::UnrecognizedArgument => Value::Unknown,
        RoutineArgumentTag::Memory => Value::Memory,
        RoutineArgumentTag::VolumeButton => Value::VolumeButton,
        RoutineArgumentTag::Fan => Value::Fan,
        RoutineArgumentTag::LedLitUp => Value::LedLitUp,
        RoutineArgumentTag::NetworkBandwidth => Value::NetworkBandwidth,
        RoutineArgumentTag::CameraFrameAnalysis => Value::CameraFrameAnalysis,
        RoutineArgumentTag::KeyboardBacklight => Value::KeyboardBacklight,
        RoutineArgumentTag::AudioDriver
        | RoutineArgumentTag::BatteryDischarge
        | RoutineArgumentTag::BluetoothDiscovery
        | RoutineArgumentTag::BluetoothPairing
        | RoutineArgumentTag::BluetoothPower
        | RoutineArgumentTag::BluetoothScanning
        | RoutineArgumentTag::CameraAvailability
        | RoutineArgumentTag::CpuCache
        | RoutineArgumentTag::CpuStress
        | RoutineArgumentTag::DiskRead
        | RoutineArgumentTag::FloatingPoint
        | RoutineArgumentTag::PrimeSearch
        | RoutineArgumentTag::SensitiveSensor
        | RoutineArgumentTag::UfsLifetime
        | RoutineArgumentTag::Urandom => {
            panic!("ConvertToHistogramValue: no histogram value for {tag:?}")
        }
    }
}

/// `RecordRoutineCreation`.
///
/// # Panics
///
/// See [`convert_to_histogram_value`].
pub fn record_routine_creation(histograms: &Histograms, tag: RoutineArgumentTag) {
    histograms.record(
        "ChromeOS.TelemetryExtension.RoutineCreation",
        i64::from(convert_to_histogram_value(tag) as i32),
    );
}

/// `RecordRoutineSupportedStatusQuery`.
///
/// # Panics
///
/// See [`convert_to_histogram_value`].
pub fn record_routine_supported_status_query(histograms: &Histograms, tag: RoutineArgumentTag) {
    histograms.record(
        "ChromeOS.TelemetryExtension.RoutineSupportedStatusQuery",
        i64::from(convert_to_histogram_value(tag) as i32),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `kAllRoutineCategories`: every tag that has a histogram value, with it.
    const ALL_ROUTINE_CATEGORIES: [(RoutineArgumentTag, DiagnosticRoutineCategoryHistogramValue);
        8] = [
        (
            RoutineArgumentTag::UnrecognizedArgument,
            DiagnosticRoutineCategoryHistogramValue::Unknown,
        ),
        (
            RoutineArgumentTag::Memory,
            DiagnosticRoutineCategoryHistogramValue::Memory,
        ),
        (
            RoutineArgumentTag::VolumeButton,
            DiagnosticRoutineCategoryHistogramValue::VolumeButton,
        ),
        (
            RoutineArgumentTag::Fan,
            DiagnosticRoutineCategoryHistogramValue::Fan,
        ),
        (
            RoutineArgumentTag::LedLitUp,
            DiagnosticRoutineCategoryHistogramValue::LedLitUp,
        ),
        (
            RoutineArgumentTag::NetworkBandwidth,
            DiagnosticRoutineCategoryHistogramValue::NetworkBandwidth,
        ),
        (
            RoutineArgumentTag::CameraFrameAnalysis,
            DiagnosticRoutineCategoryHistogramValue::CameraFrameAnalysis,
        ),
        (
            RoutineArgumentTag::KeyboardBacklight,
            DiagnosticRoutineCategoryHistogramValue::KeyboardBacklight,
        ),
    ];

    #[test]
    fn the_table_covers_every_bucket_once() {
        assert_eq!(
            ALL_ROUTINE_CATEGORIES.len(),
            DiagnosticRoutineCategoryHistogramValue::MAX_VALUE as usize + 1
        );
        for bucket in 0..=DiagnosticRoutineCategoryHistogramValue::MAX_VALUE as i32 {
            let count = ALL_ROUTINE_CATEGORIES
                .iter()
                .filter(|(_, value)| *value as i32 == bucket)
                .count();
            assert_eq!(count, 1, "bucket {bucket}");
        }
    }

    #[test]
    fn routine_creation_is_recorded_for_each_category() {
        const NAME: &str = "ChromeOS.TelemetryExtension.RoutineCreation";
        for (tag, sample) in ALL_ROUTINE_CATEGORIES {
            let histograms = Histograms::default();
            assert_eq!(histograms.count(NAME, sample as i64), 0);
            record_routine_creation(&histograms, tag);
            assert_eq!(histograms.count(NAME, sample as i64), 1, "{tag:?}");
        }
    }

    #[test]
    fn supported_status_query_is_recorded_for_each_category() {
        const NAME: &str = "ChromeOS.TelemetryExtension.RoutineSupportedStatusQuery";
        for (tag, sample) in ALL_ROUTINE_CATEGORIES {
            let histograms = Histograms::default();
            assert_eq!(histograms.count(NAME, sample as i64), 0);
            record_routine_supported_status_query(&histograms, tag);
            assert_eq!(histograms.count(NAME, sample as i64), 1, "{tag:?}");
        }
    }

    #[test]
    #[should_panic(expected = "no histogram value")]
    fn an_unsupported_tag_is_a_programming_error() {
        let histograms = Histograms::default();
        record_routine_creation(&histograms, RoutineArgumentTag::Fan);
        record_routine_creation(&histograms, RoutineArgumentTag::Urandom);
    }
}
