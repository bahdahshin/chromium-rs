// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `Geoposition`: one location fix, or the error that replaced it.
//!
//! Ports `geoposition.h` and `geoposition.cc`.

use chromium_base::time::Time;

/// Latitude and longitude of a fix that has not been set. Both lie outside
/// their valid ranges, so they cannot be mistaken for a real fix.
const BAD_LATITUDE_LONGITUDE: f64 = 200.0;

/// Accuracy must be non-negative, so -1 marks an accuracy that is not set.
const BAD_ACCURACY: f64 = -1.0;

/// Geolocation API client status. The server status is reported in
/// `error_code` instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Nothing has been received yet.
    None = 0,
    /// The response was successful.
    Ok = 1,
    /// A error object was received.
    ServerError = 2,
    /// No response, or a response that could not be used.
    NetworkError = 3,
    /// The request was stopped because of its timeout.
    Timeout = 4,
}

/// Names of the status values, in the order of their numbers.
const STATUS_STRINGS: [&str; 5] = ["NONE", "OK", "SERVER_ERROR", "NETWORK_ERROR", "TIMEOUT"];

/// A location fix, or the error that replaced it. Every field starts at a
/// sentinel value that marks it as invalid.
#[derive(Clone, Debug, PartialEq)]
pub struct Geoposition {
    /// Latitude in decimal degrees north.
    pub latitude: f64,
    /// Longitude in decimal degrees west.
    pub longitude: f64,
    /// Accuracy of the horizontal position in meters.
    pub accuracy: f64,
    /// Value of `error.code` in the server response.
    pub error_code: i32,
    /// Human-readable error message.
    pub error_message: String,
    /// When this position was acquired, from the host clock (not the source
    /// device's clock).
    pub timestamp: Time,
    /// See [`Status`].
    pub status: Status,
}

impl Default for Geoposition {
    fn default() -> Self {
        Self {
            latitude: BAD_LATITUDE_LONGITUDE,
            longitude: BAD_LATITUDE_LONGITUDE,
            accuracy: BAD_ACCURACY,
            error_code: 0,
            error_message: String::new(),
            timestamp: Time::default(),
            status: Status::None,
        }
    }
}

impl Geoposition {
    /// A valid fix has a valid latitude, longitude, accuracy and timestamp,
    /// and the status is [`Status::Ok`]. NaN values are never valid, since
    /// every comparison with NaN is false.
    pub fn valid(&self) -> bool {
        self.latitude >= -90.0
            && self.latitude <= 90.0
            && self.longitude >= -180.0
            && self.longitude <= 180.0
            && self.accuracy >= 0.0
            && !self.timestamp.is_null()
            && self.status == Status::Ok
    }

    /// Formats the fix the way `Geoposition::ToString` does, with `%f` and
    /// `%u` conversions. The timestamp is not part of the output.
    pub fn to_display_string(&self) -> String {
        format!(
            "latitude={}, longitude={}, accuracy={}, error_code={}, \
             error_message='{}', status={} ({})",
            format_f6(self.latitude),
            format_f6(self.longitude),
            format_f6(self.accuracy),
            // `%u` of an `int`: the bits are printed as unsigned.
            self.error_code as u32,
            self.error_message,
            self.status as u32,
            STATUS_STRINGS
                .get(self.status as usize)
                .copied()
                .unwrap_or("unknown"),
        )
    }
}

/// Formats a double like printf's `%f` with six decimals.
fn format_f6(value: f64) -> String {
    if value.is_nan() {
        "nan".to_owned()
    } else if value.is_infinite() {
        let sign = if value > 0.0 { "" } else { "-" };
        format!("{sign}inf")
    } else {
        format!("{value:.6}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils;

    #[test]
    fn default_is_invalid_with_sentinels() {
        let position = Geoposition::default();
        assert_eq!(200.0, position.latitude);
        assert_eq!(200.0, position.longitude);
        assert_eq!(-1.0, position.accuracy);
        assert_eq!(Status::None, position.status);
        assert!(!position.valid());
        assert_eq!(
            "latitude=200.000000, longitude=200.000000, accuracy=-1.000000, \
             error_code=0, error_message='', status=0 (NONE)",
            position.to_display_string()
        );
    }

    #[test]
    fn expected_position_string() {
        let position = Geoposition {
            latitude: 51.0,
            longitude: -0.1,
            accuracy: 1200.4,
            status: Status::Ok,
            ..Geoposition::default()
        };
        assert_eq!(test_utils::EXPECTED_POSITION, position.to_display_string());
    }

    #[test]
    fn valid_needs_all_conditions() {
        let mut position = Geoposition {
            latitude: 90.0,
            longitude: -180.0,
            accuracy: 0.0,
            status: Status::Ok,
            timestamp: Time::from_time_t(1_700_000_000),
            ..Geoposition::default()
        };
        assert!(position.valid());
        position.latitude = 90.5;
        assert!(!position.valid());
        position.latitude = 0.0;
        position.accuracy = -0.5;
        assert!(!position.valid());
        position.accuracy = 1.0;
        position.timestamp = Time::default();
        assert!(!position.valid());
        position.timestamp = Time::from_time_t(1_700_000_000);
        position.status = Status::Timeout;
        assert!(!position.valid());
    }

    #[test]
    fn nan_is_never_valid() {
        let position = Geoposition {
            latitude: f64::NAN,
            longitude: 0.0,
            accuracy: 1.0,
            status: Status::Ok,
            timestamp: Time::from_time_t(1),
            ..Geoposition::default()
        };
        assert!(!position.valid());
    }

    #[test]
    fn error_code_prints_as_unsigned() {
        let position = Geoposition {
            error_code: -1,
            ..Geoposition::default()
        };
        assert!(position
            .to_display_string()
            .contains("error_code=4294967295"));
    }
}
