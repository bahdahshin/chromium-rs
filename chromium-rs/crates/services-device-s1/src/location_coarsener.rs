// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/geolocation/location_coarsener.h` and `.cc`.
//!
//! The C++ snaps a position to the centre of an S2 cell at level 11, after
//! adding a random offset that drifts over time. The S2 library
//! (`third_party/s2cellid`) is not in any crate. The two S2 calls that the
//! code makes are the trait `S2Cells`, which the caller supplies.
//!
//! The C++ uses the global random numbers and `base::TimeTicks::Now()`. Here
//! they are `chromium_base::token::Random` and `chromium_base::time::Clock`.
//! `LocationCoarsener::new` uses the system versions.

use std::f64::consts::PI;
use std::sync::OnceLock;
use std::time::Instant;

use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_base::token::{Random, SystemRandom};
use chromium_mojom::services::device::public::mojom::geoposition::{
    kBadAccuracy, kBadAltitude, kBadHeading, kBadSpeed, Geoposition,
};

/// `kMinApproximateAccuracyMeters`.
const MIN_APPROXIMATE_ACCURACY_METERS: f64 = 2000.0;
/// `kOffsetUpdateInterval`.
const OFFSET_UPDATE_INTERVAL: TimeDelta = TimeDelta::from_hours(1);
/// `kOffsetStandardDeviationMeters`.
const OFFSET_STANDARD_DEVIATION_METERS: f64 = MIN_APPROXIMATE_ACCURACY_METERS / 4.0;
/// `kMetersPerDegreeLatitude`.
const METERS_PER_DEGREE_LATITUDE: f64 = 111_132.0;
/// The S2 cell level that the position is snapped to (`kDefaultS2CellLevel`).
const DEFAULT_S2_CELL_LEVEL: i32 = 11;

/// The S2 geometry that `LocationCoarsener` uses. Coordinates are in degrees.
pub trait S2Cells {
    /// `S2LatLng::FromDegrees(latitude, longitude).Normalized()`.
    fn normalized(&self, latitude_degrees: f64, longitude_degrees: f64) -> (f64, f64);

    /// `S2CellId(latlng).parent(level).ToLatLng()`, for a normalized point.
    /// Returns the latitude and longitude of the centre of the cell.
    fn cell_center(&self, latitude_degrees: f64, longitude_degrees: f64, level: i32) -> (f64, f64);
}

/// `base::TimeTicks::Now()` and `base::Time::Now()`, from the system clock.
#[derive(Debug, Default)]
struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Time {
        let since_epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);
        Time::UNIX_EPOCH + TimeDelta::from_secs_f64(since_epoch)
    }

    fn now_ticks(&self) -> TimeTicks {
        static START: OnceLock<Instant> = OnceLock::new();
        let start = START.get_or_init(Instant::now);
        TimeTicks::default() + TimeDelta::from_secs_f64(start.elapsed().as_secs_f64())
    }
}

/// `std::clamp(value, low, high)`.
fn clamp(value: f64, low: f64, high: f64) -> f64 {
    if value < low {
        low
    } else if high < value {
        high
    } else {
        value
    }
}

/// `std::max(a, b)`: returns `a` unless `a < b`.
fn std_max(a: f64, b: f64) -> f64 {
    if a < b {
        b
    } else {
        a
    }
}

/// `NextGaussian()`: a Box-Muller transform of uniform numbers in (0, 1].
fn next_gaussian(random: &dyn Random) -> f64 {
    let u1 = 1.0 - random.double();
    let u2 = random.double();
    (-2.0 * u1.ln()).sqrt() * (2.0 * PI * u2).cos()
}

/// `MetersToLatitudeDegrees()`.
fn meters_to_latitude_degrees(meters: f64) -> f64 {
    meters / METERS_PER_DEGREE_LATITUDE
}

/// `MetersToLongitudeDegrees()`. The latitude is clamped to 89.9 degrees
/// either way, so that the cosine does not reach zero.
fn meters_to_longitude_degrees(meters: f64, latitude_degrees: f64) -> f64 {
    const MAX_LATITUDE_FOR_LONGITUDE_CONVERSION: f64 = 89.9;
    let clamped_lat = clamp(
        latitude_degrees,
        -MAX_LATITUDE_FOR_LONGITUDE_CONVERSION,
        MAX_LATITUDE_FOR_LONGITUDE_CONVERSION,
    );
    let lat_radians = clamped_lat * PI / 180.0;
    meters / (METERS_PER_DEGREE_LATITUDE * lat_radians.cos())
}

/// `device::LocationCoarsener`.
pub struct LocationCoarsener {
    s2: Box<dyn S2Cells>,
    random: Box<dyn Random>,
    clock: Box<dyn Clock>,
    offset_latitude_meters: f64,
    offset_longitude_meters: f64,
    last_offset_update_time: TimeTicks,
}

impl LocationCoarsener {
    /// `LocationCoarsener()`, with the system random numbers and clock.
    pub fn new(s2: Box<dyn S2Cells>) -> Self {
        Self::with_sources(s2, Box::new(SystemRandom), Box::new(SystemClock))
    }

    /// `LocationCoarsener()` with the random numbers and the clock supplied.
    /// The offsets are drawn in the same order as in the C++: latitude first.
    pub fn with_sources(
        s2: Box<dyn S2Cells>,
        random: Box<dyn Random>,
        clock: Box<dyn Clock>,
    ) -> Self {
        let offset_latitude_meters =
            next_gaussian(random.as_ref()) * OFFSET_STANDARD_DEVIATION_METERS;
        let offset_longitude_meters =
            next_gaussian(random.as_ref()) * OFFSET_STANDARD_DEVIATION_METERS;
        let last_offset_update_time = clock.now_ticks();
        Self {
            s2,
            random,
            clock,
            offset_latitude_meters,
            offset_longitude_meters,
            last_offset_update_time,
        }
    }

    /// `CoarsenPosition()`: coarsens `position` in place and marks it as not
    /// precise.
    pub fn coarsen_position(&mut self, position: &mut Geoposition) {
        self.update_offsets_if_needed();

        let shifted_latitude =
            position.latitude + meters_to_latitude_degrees(self.offset_latitude_meters);
        let shifted_longitude = position.longitude
            + meters_to_longitude_degrees(self.offset_longitude_meters, position.latitude);

        let (normalized_lat, normalized_lng) =
            self.s2.normalized(shifted_latitude, shifted_longitude);
        let (center_lat, center_lng) =
            self.s2
                .cell_center(normalized_lat, normalized_lng, DEFAULT_S2_CELL_LEVEL);

        position.latitude = center_lat;
        position.longitude = center_lng;
        // The C++ comment explains the choice: the floor of 2000 m is used
        // instead of adding the errors, as Android does. A larger accuracy
        // from the provider is kept.
        position.accuracy = std_max(position.accuracy, MIN_APPROXIMATE_ACCURACY_METERS);
        position.altitude = kBadAltitude;
        position.altitude_accuracy = kBadAccuracy;
        position.heading = kBadHeading;
        position.speed = kBadSpeed;
        position.is_precise = false;
    }

    /// `SetOffsetMetersForTesting()`.
    pub fn set_offset_meters_for_testing(&mut self, latitude_meters: f64, longitude_meters: f64) {
        self.offset_latitude_meters = latitude_meters;
        self.offset_longitude_meters = longitude_meters;
        self.last_offset_update_time = self.clock.now_ticks();
    }

    /// `offset_latitude_meters_for_testing()`.
    pub fn offset_latitude_meters_for_testing(&self) -> f64 {
        self.offset_latitude_meters
    }

    /// `offset_longitude_meters_for_testing()`.
    pub fn offset_longitude_meters_for_testing(&self) -> f64 {
        self.offset_longitude_meters
    }

    /// `UpdateOffsetsIfNeeded()`: once an hour, blends new Gaussian noise into
    /// the offsets.
    fn update_offsets_if_needed(&mut self) {
        let now = self.clock.now_ticks();
        if now - self.last_offset_update_time >= OFFSET_UPDATE_INTERVAL {
            // Weight of new Gaussian noise blended into the offset each hour.
            const NEW_OFFSET_WEIGHT: f64 = 0.03;
            // Equivalent to sqrt(1 - kNewOffsetWeight^2) to preserve variance.
            const OLD_OFFSET_WEIGHT: f64 = 0.9995498987;

            self.offset_latitude_meters = self.offset_latitude_meters * OLD_OFFSET_WEIGHT
                + next_gaussian(self.random.as_ref())
                    * OFFSET_STANDARD_DEVIATION_METERS
                    * NEW_OFFSET_WEIGHT;
            self.offset_longitude_meters = self.offset_longitude_meters * OLD_OFFSET_WEIGHT
                + next_gaussian(self.random.as_ref())
                    * OFFSET_STANDARD_DEVIATION_METERS
                    * NEW_OFFSET_WEIGHT;
            self.last_offset_update_time = now;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    use chromium_base::time::TestClock;
    use chromium_base::token::TestRandom;
    use services_on_device_model_s1::geoposition::validate_geoposition;

    /// Stands in for S2. `normalized` does what `S2LatLng::Normalized()` does
    /// to the point: it clamps the latitude to [-90, 90], and wraps the
    /// longitude into [-180, 180]. The cell centre is the point itself, so the
    /// S2 cell centre is not checked by these tests; see lib.rs.
    struct IdentityS2;

    impl S2Cells for IdentityS2 {
        fn normalized(&self, latitude_degrees: f64, longitude_degrees: f64) -> (f64, f64) {
            let latitude = latitude_degrees.clamp(-90.0, 90.0);
            let longitude =
                longitude_degrees - 360.0 * (longitude_degrees / 360.0).round_ties_even();
            (latitude, longitude)
        }

        fn cell_center(
            &self,
            latitude_degrees: f64,
            longitude_degrees: f64,
            _level: i32,
        ) -> (f64, f64) {
            (latitude_degrees, longitude_degrees)
        }
    }

    const MIN_ACCURACY: f64 = 2000.0;

    fn make_precise_position(latitude: f64, longitude: f64, accuracy: f64) -> Geoposition {
        Geoposition {
            latitude,
            longitude,
            accuracy,
            altitude: 42.5,
            altitude_accuracy: 5.0,
            heading: 180.0,
            speed: 3.5,
            timestamp: chromium_base::time::Time::UNIX_EPOCH,
            is_precise: true,
        }
    }

    /// A coarsener with a fixed random seed and a clock that the test moves.
    fn coarsener_with_clock(clock: &TestClock) -> LocationCoarsener {
        LocationCoarsener::with_sources(
            Box::new(IdentityS2),
            Box::new(TestRandom(Cell::new(0x5eed))),
            Box::new(clock.clone()),
        )
    }

    #[test]
    fn preserves_accuracy_larger_than_minimum_floor() {
        let clock = TestClock::default();
        let mut coarsener = coarsener_with_clock(&clock);
        // Any valid coordinates can be used here; they do not affect the floor.
        let mut position = make_precise_position(37.4219999, -122.0840575, 3500.0);

        coarsener.coarsen_position(&mut position);

        assert_eq!(position.accuracy, 3500.0);
        assert!(!position.is_precise);
    }

    #[test]
    fn coarsens_position_and_strips_sensitive_fields() {
        let clock = TestClock::default();
        let mut coarsener = coarsener_with_clock(&clock);
        coarsener.set_offset_meters_for_testing(0.0, 0.0);

        let mut position = make_precise_position(37.4219999, -122.0840575, 15.0);
        coarsener.coarsen_position(&mut position);

        assert!(validate_geoposition(&position));
        assert!(!position.is_precise);
        assert_eq!(position.accuracy, MIN_ACCURACY);
        assert_eq!(position.altitude, kBadAltitude);
        assert_eq!(position.altitude_accuracy, kBadAccuracy);
        assert_eq!(position.heading, kBadHeading);
        assert_eq!(position.speed, kBadSpeed);
    }

    #[test]
    fn temporal_stability_within_one_hour_window() {
        let clock = TestClock::default();
        let mut coarsener = coarsener_with_clock(&clock);
        let raw_lat = 37.4219999;
        let raw_lng = -122.0840575;
        let mut first = make_precise_position(raw_lat, raw_lng, 20.0);
        coarsener.coarsen_position(&mut first);
        let initial_lat_offset = coarsener.offset_latitude_meters_for_testing();
        let initial_lng_offset = coarsener.offset_longitude_meters_for_testing();

        // Repeated queries within 1 hour use the same offset, and return the
        // same coordinates.
        for _ in 0..10 {
            clock.advance(TimeDelta::from_minutes(5));
            let mut subsequent = make_precise_position(raw_lat, raw_lng, 20.0);
            coarsener.coarsen_position(&mut subsequent);
            assert_eq!(subsequent.latitude, first.latitude);
            assert_eq!(subsequent.longitude, first.longitude);
            assert_eq!(
                coarsener.offset_latitude_meters_for_testing(),
                initial_lat_offset
            );
            assert_eq!(
                coarsener.offset_longitude_meters_for_testing(),
                initial_lng_offset
            );
        }

        // Passing the 1-hour interval updates the offset slowly.
        clock.advance(TimeDelta::from_minutes(15));
        let mut after_hour = make_precise_position(raw_lat, raw_lng, 20.0);
        coarsener.coarsen_position(&mut after_hour);
        assert_ne!(
            coarsener.offset_latitude_meters_for_testing(),
            initial_lat_offset
        );
        assert_ne!(
            coarsener.offset_longitude_meters_for_testing(),
            initial_lng_offset
        );
    }

    #[test]
    fn handles_polar_and_antimeridian_coordinates() {
        let clock = TestClock::default();
        let mut coarsener = coarsener_with_clock(&clock);
        coarsener.set_offset_meters_for_testing(1500.0, 1500.0);

        let mut near_pole = make_precise_position(89.99, 179.99, 10.0);
        coarsener.coarsen_position(&mut near_pole);
        assert!(validate_geoposition(&near_pole));
        assert!(!near_pole.is_precise);

        let mut south_antimeridian = make_precise_position(-89.99, -179.99, 10.0);
        coarsener.coarsen_position(&mut south_antimeridian);
        assert!(validate_geoposition(&south_antimeridian));
        assert!(!south_antimeridian.is_precise);
    }

    #[test]
    fn zero_and_small_accuracy_clamped_to_minimum_floor() {
        let clock = TestClock::default();
        let mut coarsener = coarsener_with_clock(&clock);
        for input_accuracy in [0.0, 5.0, 15.0, 100.0, 1999.9] {
            let mut position = make_precise_position(37.4219999, -122.0840575, input_accuracy);
            coarsener.coarsen_position(&mut position);
            assert_eq!(position.accuracy, MIN_ACCURACY);
            assert!(!position.is_precise);
        }
    }

    #[test]
    fn equator_and_prime_meridian() {
        let clock = TestClock::default();
        let mut coarsener = coarsener_with_clock(&clock);
        coarsener.set_offset_meters_for_testing(0.0, 0.0);

        let mut position = make_precise_position(0.0, 0.0, 10.0);
        coarsener.coarsen_position(&mut position);

        assert!(validate_geoposition(&position));
        assert!(!position.is_precise);
        assert_eq!(position.accuracy, MIN_ACCURACY);
    }

    #[test]
    fn multiple_hour_drift_and_preserved_variance() {
        let clock = TestClock::default();
        let mut coarsener = coarsener_with_clock(&clock);
        let mut initial = make_precise_position(37.4219999, -122.0840575, 10.0);
        coarsener.coarsen_position(&mut initial);
        let mut prev_lat_offset = coarsener.offset_latitude_meters_for_testing();
        let mut prev_lng_offset = coarsener.offset_longitude_meters_for_testing();

        for _hour in 1..=5 {
            clock.advance(TimeDelta::from_hours(1));
            let mut next_pos = make_precise_position(37.4219999, -122.0840575, 10.0);
            coarsener.coarsen_position(&mut next_pos);
            let curr_lat_offset = coarsener.offset_latitude_meters_for_testing();
            let curr_lng_offset = coarsener.offset_longitude_meters_for_testing();
            assert_ne!(curr_lat_offset, prev_lat_offset);
            assert_ne!(curr_lng_offset, prev_lng_offset);
            assert!(curr_lat_offset.abs() < 3500.0);
            assert!(curr_lng_offset.abs() < 3500.0);
            prev_lat_offset = curr_lat_offset;
            prev_lng_offset = curr_lng_offset;
        }
    }

    #[test]
    fn set_offset_meters_for_testing_reproducibility() {
        let clock = TestClock::default();
        let mut coarsener1 = coarsener_with_clock(&clock);
        let mut coarsener2 = coarsener_with_clock(&clock);
        coarsener1.set_offset_meters_for_testing(250.0, -400.0);
        coarsener2.set_offset_meters_for_testing(250.0, -400.0);
        let mut pos1 = make_precise_position(48.8584, 2.2945, 5.0);
        let mut pos2 = make_precise_position(48.8584, 2.2945, 5.0);

        coarsener1.coarsen_position(&mut pos1);
        coarsener2.coarsen_position(&mut pos2);

        assert_eq!(pos1.latitude, pos2.latitude);
        assert_eq!(pos1.longitude, pos2.longitude);
        assert_eq!(pos1.accuracy, pos2.accuracy);
    }
}
