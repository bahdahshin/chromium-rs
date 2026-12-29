// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/bluetooth_low_energy_scan_filter.h` and `.cc`.
//!
//! The `DVLOG(1)` messages of the validation are left out. The C++ `Create`
//! overloads are [`BluetoothLowEnergyScanFilter::create`] (with a [`Range`])
//! and [`BluetoothLowEnergyScanFilter::create_with_rssi_thresholds`].

use chromium_base::time::TimeDelta;

/// `kRSSIThresholdMin`.
const RSSI_THRESHOLD_MIN: i16 = -127;
/// `kRSSIThresholdMax`.
const RSSI_THRESHOLD_MAX: i16 = 20;
/// `kTimeoutMin`.
const TIMEOUT_MIN: TimeDelta = TimeDelta::from_secs(1);
/// `kTimeoutMax`.
const TIMEOUT_MAX: TimeDelta = TimeDelta::from_secs(300);
/// `kPatternValueMaxLength`: the start position plus the length of the value.
const PATTERN_VALUE_MAX_LENGTH: usize = 31;
/// `kRSSISamplingPeriodMin`.
const RSSI_SAMPLING_PERIOD_MIN: TimeDelta = TimeDelta::from_millis(0);
/// `kRSSISamplingPeriodMax`.
const RSSI_SAMPLING_PERIOD_MAX: TimeDelta = TimeDelta::from_millis(254000);
/// `kImmediateDeviceFoundRSSIThreshold`.
const IMMEDIATE_DEVICE_FOUND_RSSI_THRESHOLD: i16 = -60;
/// `kImmediateDeviceLostRSSIThreshold`.
const IMMEDIATE_DEVICE_LOST_RSSI_THRESHOLD: i16 = -75;
/// `kNearDeviceFoundRSSIThreshold`.
const NEAR_DEVICE_FOUND_RSSI_THRESHOLD: i16 = -65;
/// `kNearDeviceLostRSSIThreshold`.
const NEAR_DEVICE_LOST_RSSI_THRESHOLD: i16 = -80;
/// `kFarDeviceFoundRSSIThreshold`.
const FAR_DEVICE_FOUND_RSSI_THRESHOLD: i16 = -85;
/// `kFarDeviceLostRSSIThreshold`.
const FAR_DEVICE_LOST_RSSI_THRESHOLD: i16 = -100;

/// `BluetoothLowEnergyScanFilter::AdvertisementDataType`: the standard data
/// types of the Generic Access Profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum AdvertisementDataType {
    /// `kFlags`.
    Flags = 0x01,
    /// `kServiceUUIDs`.
    ServiceUuids = 0x03,
    /// `kShortenedLocalName`.
    ShortenedLocalName = 0x08,
    /// `kCompleteLocalName`.
    CompleteLocalName = 0x09,
    /// `kListOf16BitServiceSolicitationUUIDs`.
    ListOf16BitServiceSolicitationUuids = 0x14,
    /// `kListOf128BitServiceSolicitationUUIDs`.
    ListOf128BitServiceSolicitationUuids = 0x15,
    /// `kServiceData`.
    ServiceData = 0x16,
    /// `kServiceData32BitUUID`.
    ServiceData32BitUuid = 0x20,
    /// `kServiceData128BitUUID`.
    ServiceData128BitUuid = 0x21,
    /// `kListOf32BitServiceSolicitationUUIDs`.
    ListOf32BitServiceSolicitationUuids = 0x1F,
    /// `kBroadcastCode`.
    BroadcastCode = 0x2D,
    /// `kManufacturerSpecificData`.
    ManufacturerSpecificData = 0xFF,
}

/// `BluetoothLowEnergyScanFilter::Range`: a distance that gives the RSSI
/// thresholds. The distances are rough guides.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Range {
    /// Roughly 1.5 ft.
    Immediate,
    /// Roughly 6 ft.
    Near,
    /// Roughly 20 ft.
    Far,
}

/// `BluetoothLowEnergyScanFilter::Pattern`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern {
    /// `start_position_`.
    start_position: u8,
    /// `data_type_`.
    data_type: AdvertisementDataType,
    /// `value_`.
    value: Vec<u8>,
}

impl Pattern {
    /// `Pattern(start_position, data_type, value)`.
    pub fn new(start_position: u8, data_type: AdvertisementDataType, value: &[u8]) -> Self {
        Self {
            start_position,
            data_type,
            value: value.to_vec(),
        }
    }

    /// `IsValid`: the start position plus the length of the value must be at
    /// most 31 bytes.
    pub fn is_valid(&self) -> bool {
        usize::from(self.start_position) + self.value.len() <= PATTERN_VALUE_MAX_LENGTH
    }

    /// `start_position()`.
    pub fn start_position(&self) -> u8 {
        self.start_position
    }

    /// `data_type()`.
    pub fn data_type(&self) -> AdvertisementDataType {
        self.data_type
    }

    /// `value()`.
    pub fn value(&self) -> &[u8] {
        &self.value
    }
}

/// `BluetoothLowEnergyScanFilter`. Made by [`BluetoothLowEnergyScanFilter::create`]
/// or [`BluetoothLowEnergyScanFilter::create_with_rssi_thresholds`], which
/// return None when the parameters are not valid.
#[derive(Clone, Debug, PartialEq)]
pub struct BluetoothLowEnergyScanFilter {
    /// `device_found_rssi_threshold_`.
    device_found_rssi_threshold: i16,
    /// `device_lost_rssi_threshold_`.
    device_lost_rssi_threshold: i16,
    /// `device_found_timeout_`.
    device_found_timeout: TimeDelta,
    /// `device_lost_timeout_`.
    device_lost_timeout: TimeDelta,
    /// `patterns_`.
    patterns: Vec<Pattern>,
    /// `rssi_sampling_period_`, rounded up to 100 ms when it is set.
    rssi_sampling_period: Option<TimeDelta>,
}

/// `GetDeviceFoundRSSIThreshold`.
fn get_device_found_rssi_threshold(range: Range) -> i16 {
    match range {
        Range::Immediate => IMMEDIATE_DEVICE_FOUND_RSSI_THRESHOLD,
        Range::Near => NEAR_DEVICE_FOUND_RSSI_THRESHOLD,
        Range::Far => FAR_DEVICE_FOUND_RSSI_THRESHOLD,
    }
}

/// `GetDeviceLostRSSIThreshold`.
fn get_device_lost_rssi_threshold(range: Range) -> i16 {
    match range {
        Range::Immediate => IMMEDIATE_DEVICE_LOST_RSSI_THRESHOLD,
        Range::Near => NEAR_DEVICE_LOST_RSSI_THRESHOLD,
        Range::Far => FAR_DEVICE_LOST_RSSI_THRESHOLD,
    }
}

/// `base::TimeDelta::CeilToMultiple`. The C++ `magnitude()` of the interval is
/// `saturating_abs` here, and sums saturate instead of overflowing.
fn ceil_to_multiple(delta: TimeDelta, interval: TimeDelta) -> TimeDelta {
    if delta.is_infinite() || interval.in_micros() == 0 {
        return delta;
    }
    let micros = delta.in_micros();
    let interval_micros = interval.in_micros().saturating_abs();
    let remainder = micros % interval_micros;
    if micros < 0 {
        return TimeDelta::from_micros(micros.saturating_sub(remainder));
    }
    if remainder == 0 {
        delta
    } else {
        TimeDelta::from_micros(
            micros
                .saturating_sub(remainder)
                .saturating_add(interval_micros),
        )
    }
}

/// `GetRoundedRSSISamplingPeriod`. Negative periods are not rounded.
fn get_rounded_rssi_sampling_period(rssi_sampling_period: TimeDelta) -> TimeDelta {
    // Do not round negative numbers to zero.
    if rssi_sampling_period.in_millis() < 0 {
        return rssi_sampling_period;
    }
    ceil_to_multiple(rssi_sampling_period, TimeDelta::from_millis(100))
}

impl BluetoothLowEnergyScanFilter {
    /// `Create(range, ...)`: the thresholds come from `device_range`.
    pub fn create(
        device_range: Range,
        device_found_timeout: TimeDelta,
        device_lost_timeout: TimeDelta,
        patterns: &[Pattern],
        rssi_sampling_period: Option<TimeDelta>,
    ) -> Option<Box<Self>> {
        Self::create_with_rssi_thresholds(
            get_device_found_rssi_threshold(device_range),
            get_device_lost_rssi_threshold(device_range),
            device_found_timeout,
            device_lost_timeout,
            patterns,
            rssi_sampling_period,
        )
    }

    /// `Create(device_found_rssi_threshold, device_lost_rssi_threshold, ...)`.
    pub fn create_with_rssi_thresholds(
        device_found_rssi_threshold: i16,
        device_lost_rssi_threshold: i16,
        device_found_timeout: TimeDelta,
        device_lost_timeout: TimeDelta,
        patterns: &[Pattern],
        rssi_sampling_period: Option<TimeDelta>,
    ) -> Option<Box<Self>> {
        let filter = Box::new(Self::new(
            device_found_rssi_threshold,
            device_lost_rssi_threshold,
            device_found_timeout,
            device_lost_timeout,
            patterns.to_vec(),
            rssi_sampling_period,
        ));
        if !filter.is_valid() {
            return None;
        }
        Some(filter)
    }

    /// The constructor. It rounds `rssi_sampling_period` up to 100 ms, because
    /// the BlueZ API only supports 100 ms steps.
    fn new(
        device_found_rssi_threshold: i16,
        device_lost_rssi_threshold: i16,
        device_found_timeout: TimeDelta,
        device_lost_timeout: TimeDelta,
        patterns: Vec<Pattern>,
        rssi_sampling_period: Option<TimeDelta>,
    ) -> Self {
        Self {
            device_found_rssi_threshold,
            device_lost_rssi_threshold,
            device_found_timeout,
            device_lost_timeout,
            patterns,
            rssi_sampling_period: rssi_sampling_period.map(get_rounded_rssi_sampling_period),
        }
    }

    /// `device_found_rssi_threshold()`.
    pub fn device_found_rssi_threshold(&self) -> i16 {
        self.device_found_rssi_threshold
    }

    /// `device_lost_rssi_threshold()`.
    pub fn device_lost_rssi_threshold(&self) -> i16 {
        self.device_lost_rssi_threshold
    }

    /// `device_found_timeout()`.
    pub fn device_found_timeout(&self) -> TimeDelta {
        self.device_found_timeout
    }

    /// `device_lost_timeout()`.
    pub fn device_lost_timeout(&self) -> TimeDelta {
        self.device_lost_timeout
    }

    /// `patterns()`.
    pub fn patterns(&self) -> &[Pattern] {
        &self.patterns
    }

    /// `rssi_sampling_period()`.
    pub fn rssi_sampling_period(&self) -> Option<TimeDelta> {
        self.rssi_sampling_period
    }

    /// `IsValid`: checks the thresholds, the timeouts, the patterns and the
    /// RSSI sampling period, in this order.
    fn is_valid(&self) -> bool {
        if self.device_found_rssi_threshold < RSSI_THRESHOLD_MIN
            || self.device_lost_rssi_threshold < RSSI_THRESHOLD_MIN
        {
            return false;
        }
        if self.device_found_rssi_threshold > RSSI_THRESHOLD_MAX
            || self.device_lost_rssi_threshold > RSSI_THRESHOLD_MAX
        {
            return false;
        }
        if self.device_found_rssi_threshold <= self.device_lost_rssi_threshold {
            return false;
        }
        if self.device_found_timeout < TIMEOUT_MIN || self.device_lost_timeout < TIMEOUT_MIN {
            return false;
        }
        if self.device_found_timeout > TIMEOUT_MAX || self.device_lost_timeout > TIMEOUT_MAX {
            return false;
        }
        if self.patterns.is_empty() {
            return false;
        }
        if !self.patterns.iter().all(Pattern::is_valid) {
            return false;
        }
        if let Some(period) = self.rssi_sampling_period {
            if period < RSSI_SAMPLING_PERIOD_MIN || period > RSSI_SAMPLING_PERIOD_MAX {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Values for a valid filter configuration.
    const DEVICE_FOUND_RSSI_THRESHOLD: i16 = -80;
    const DEVICE_LOST_RSSI_THRESHOLD: i16 = -100;
    const DEVICE_FOUND_TIMEOUT: TimeDelta = TimeDelta::from_secs(1);
    const DEVICE_LOST_TIMEOUT: TimeDelta = TimeDelta::from_secs(5);
    const PATTERN_VALUE: [u8; 1] = [0xff];

    fn get_pattern() -> Pattern {
        Pattern::new(0, AdvertisementDataType::ServiceData, &PATTERN_VALUE)
    }

    /// Creates a filter with the given thresholds and timeouts, the default
    /// pattern and no RSSI sampling period.
    fn create_with_values(
        found_rssi: i16,
        lost_rssi: i16,
        found_timeout: TimeDelta,
        lost_timeout: TimeDelta,
    ) -> Option<Box<BluetoothLowEnergyScanFilter>> {
        BluetoothLowEnergyScanFilter::create_with_rssi_thresholds(
            found_rssi,
            lost_rssi,
            found_timeout,
            lost_timeout,
            &[get_pattern()],
            None,
        )
    }

    #[test]
    fn valid() {
        let filter = BluetoothLowEnergyScanFilter::create_with_rssi_thresholds(
            DEVICE_FOUND_RSSI_THRESHOLD,
            DEVICE_LOST_RSSI_THRESHOLD,
            DEVICE_FOUND_TIMEOUT,
            DEVICE_LOST_TIMEOUT,
            &[get_pattern()],
            None,
        );
        assert!(filter.is_some());
    }

    #[test]
    fn invalid_no_pattern() {
        let filter = BluetoothLowEnergyScanFilter::create_with_rssi_thresholds(
            DEVICE_FOUND_RSSI_THRESHOLD,
            DEVICE_LOST_RSSI_THRESHOLD,
            DEVICE_FOUND_TIMEOUT,
            DEVICE_LOST_TIMEOUT,
            &[],
            None,
        );
        assert!(filter.is_none());
    }

    #[test]
    fn invalid_pattern_too_long() {
        let pattern = Pattern::new(64, AdvertisementDataType::ServiceData, &PATTERN_VALUE);
        let filter = BluetoothLowEnergyScanFilter::create_with_rssi_thresholds(
            DEVICE_FOUND_RSSI_THRESHOLD,
            DEVICE_LOST_RSSI_THRESHOLD,
            DEVICE_FOUND_TIMEOUT,
            DEVICE_LOST_TIMEOUT,
            &[pattern],
            None,
        );
        assert!(filter.is_none());
    }

    #[test]
    fn invalid_bad_timeout() {
        let filter = create_with_values(
            DEVICE_FOUND_RSSI_THRESHOLD,
            DEVICE_LOST_RSSI_THRESHOLD,
            DEVICE_FOUND_TIMEOUT,
            TimeDelta::from_secs(0),
        );
        assert!(filter.is_none());

        let filter = create_with_values(
            DEVICE_FOUND_RSSI_THRESHOLD,
            DEVICE_LOST_RSSI_THRESHOLD,
            DEVICE_FOUND_TIMEOUT,
            TimeDelta::from_secs(301),
        );
        assert!(filter.is_none());
    }

    #[test]
    fn invalid_bad_rssi_sampling_period() {
        let filter = BluetoothLowEnergyScanFilter::create_with_rssi_thresholds(
            DEVICE_FOUND_RSSI_THRESHOLD,
            DEVICE_LOST_RSSI_THRESHOLD,
            DEVICE_FOUND_TIMEOUT,
            TimeDelta::from_secs(0),
            &[get_pattern()],
            Some(TimeDelta::from_millis(-1)),
        );
        assert!(filter.is_none());

        let filter = BluetoothLowEnergyScanFilter::create_with_rssi_thresholds(
            DEVICE_FOUND_RSSI_THRESHOLD,
            DEVICE_LOST_RSSI_THRESHOLD,
            DEVICE_FOUND_TIMEOUT,
            TimeDelta::from_secs(301),
            &[get_pattern()],
            Some(TimeDelta::from_millis(254001)),
        );
        assert!(filter.is_none());
    }

    #[test]
    fn valid_rssi_sampling_period() {
        let make = |period: Option<TimeDelta>| {
            BluetoothLowEnergyScanFilter::create_with_rssi_thresholds(
                DEVICE_FOUND_RSSI_THRESHOLD,
                DEVICE_LOST_RSSI_THRESHOLD,
                DEVICE_FOUND_TIMEOUT,
                DEVICE_LOST_TIMEOUT,
                &[get_pattern()],
                period,
            )
        };

        let filter = make(Some(TimeDelta::from_millis(0))).expect("valid filter");
        assert_eq!(
            filter.rssi_sampling_period().map(TimeDelta::in_millis),
            Some(0)
        );

        let filter = make(Some(TimeDelta::from_millis(254000))).expect("valid filter");
        assert_eq!(
            filter.rssi_sampling_period().map(TimeDelta::in_millis),
            Some(254000)
        );

        let filter = make(Some(TimeDelta::from_millis(23))).expect("valid filter");
        assert_eq!(
            filter.rssi_sampling_period().map(TimeDelta::in_millis),
            Some(100)
        );

        let filter = make(None).expect("valid filter");
        assert_eq!(filter.rssi_sampling_period(), None);
    }

    #[test]
    fn invalid_bad_thresholds() {
        let filter = create_with_values(
            -128,
            DEVICE_LOST_RSSI_THRESHOLD,
            DEVICE_FOUND_TIMEOUT,
            DEVICE_LOST_TIMEOUT,
        );
        assert!(filter.is_none());

        let filter = create_with_values(
            21,
            DEVICE_LOST_RSSI_THRESHOLD,
            DEVICE_FOUND_TIMEOUT,
            DEVICE_LOST_TIMEOUT,
        );
        assert!(filter.is_none());

        let filter = create_with_values(
            DEVICE_FOUND_RSSI_THRESHOLD,
            -128,
            DEVICE_FOUND_TIMEOUT,
            DEVICE_LOST_TIMEOUT,
        );
        assert!(filter.is_none());

        let filter = create_with_values(
            DEVICE_FOUND_RSSI_THRESHOLD,
            21,
            DEVICE_FOUND_TIMEOUT,
            DEVICE_LOST_TIMEOUT,
        );
        assert!(filter.is_none());

        // Expect a failure if the "device lost" threshold is greater than the
        // "device found" threshold.
        let filter = create_with_values(-80, -60, DEVICE_FOUND_TIMEOUT, DEVICE_LOST_TIMEOUT);
        assert!(filter.is_none());
    }

    #[test]
    fn valid_using_range() {
        let make = |range: Range| {
            BluetoothLowEnergyScanFilter::create(
                range,
                DEVICE_FOUND_TIMEOUT,
                DEVICE_LOST_TIMEOUT,
                &[get_pattern()],
                None,
            )
        };
        assert!(make(Range::Immediate).is_some());
        assert!(make(Range::Near).is_some());
        assert!(make(Range::Far).is_some());
    }
}
