// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/public/cpp/geolocation/geoposition.h` and `.cc`.

use chromium_mojom::services::device::public::mojom::geoposition::Geoposition;

/// `device::ValidateGeoposition()`: whether the latitude, longitude and accuracy
/// are in range and the timestamp is set.
pub fn validate_geoposition(position: &Geoposition) -> bool {
    position.latitude >= -90.0
        && position.latitude <= 90.0
        && position.longitude >= -180.0
        && position.longitude <= 180.0
        && position.accuracy >= 0.0
        && !position.timestamp.is_null()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::Time;

    fn valid() -> Geoposition {
        Geoposition {
            latitude: 10.0,
            longitude: -20.0,
            accuracy: 5.0,
            timestamp: Time::from_time_t(1_000),
            ..Geoposition::default()
        }
    }

    #[test]
    fn accepts_a_complete_position() {
        assert!(validate_geoposition(&valid()));
    }

    #[test]
    fn checks_the_ranges_and_timestamp() {
        let mut position = valid();
        position.latitude = 90.0;
        assert!(validate_geoposition(&position));
        position.latitude = 90.5;
        assert!(!validate_geoposition(&position));
        position = valid();
        position.longitude = -180.0;
        assert!(validate_geoposition(&position));
        position.longitude = 180.5;
        assert!(!validate_geoposition(&position));
        position = valid();
        position.accuracy = -0.5;
        assert!(!validate_geoposition(&position));
        position = valid();
        position.timestamp = Time::default();
        assert!(!validate_geoposition(&position));
    }
}
