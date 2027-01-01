// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/accelerometer/accelerometer_types.{h,cc}`.

use ui_gfx_s3::geometry::vector3d_f::Vector3dF;

/// `base::kMeanGravityFloat` from `base/numerics/math_constants.h`.
const MEAN_GRAVITY_FLOAT: f32 = 9.80665;

/// `kDeviationFromGravityThreshold`.
const DEVIATION_FROM_GRAVITY_THRESHOLD: f32 = 1.0;

/// `ash::AccelerometerSource`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccelerometerSource {
    /// Accelerometer is located in the device's screen. In the screen's
    /// natural orientation, positive X points to the right, consistent with the
    /// pixel position. Positive Y points up the screen. Positive Z is
    /// perpendicular to the screen, pointing outwards towards the user.
    Screen = 0,
    /// Accelerometer is located in a keyboard attached to the device's screen.
    /// If the device is open 180 degrees the orientation is consistent with the
    /// screen.
    AttachedKeyboard = 1,
}

/// `ACCELEROMETER_SOURCE_COUNT`.
pub const ACCELEROMETER_SOURCE_COUNT: usize = 2;

impl AccelerometerSource {
    /// The index of this source in the reading array.
    fn index(self) -> usize {
        self as usize
    }
}

/// `ash::AccelerometerReading`: the readings in m/s^2.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AccelerometerReading {
    /// If true, this accelerometer is being updated.
    pub present: bool,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// `ash::AccelerometerUpdate`: the last known reading of each source.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AccelerometerUpdate {
    data: [AccelerometerReading; ACCELEROMETER_SOURCE_COUNT],
}

impl AccelerometerUpdate {
    /// `has`: true if `source` has a valid value in this update.
    pub fn has(&self, source: AccelerometerSource) -> bool {
        self.get(source).present
    }

    /// `get`: the last known value for `source`.
    pub fn get(&self, source: AccelerometerSource) -> &AccelerometerReading {
        &self.data[source.index()]
    }

    /// `GetVector`: the last known value for `source` as a vector.
    pub fn get_vector(&self, source: AccelerometerSource) -> Vector3dF {
        let reading = self.get(source);
        Vector3dF::new(reading.x, reading.y, reading.z)
    }

    /// `Set`: stores a reading for `source` and marks it present.
    pub fn set(&mut self, source: AccelerometerSource, x: f32, y: f32, z: f32) {
        self.data[source.index()] = AccelerometerReading {
            present: true,
            x,
            y,
            z,
        };
    }

    /// `IsReadingStable`: a reading is stable if its deviation from gravity is
    /// small. False if the deviation is too high, or if `source` is not present
    /// in the update.
    pub fn is_reading_stable(&self, source: AccelerometerSource) -> bool {
        if !self.has(source) {
            return false;
        }
        (self.get_vector(source).length() - MEAN_GRAVITY_FLOAT).abs()
            <= DEVIATION_FROM_GRAVITY_THRESHOLD
    }

    /// `Reset`: marks every source as not present, with zero readings.
    pub fn reset(&mut self) {
        for reading in &mut self.data {
            *reading = AccelerometerReading::default();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_update_has_no_readings() {
        let update = AccelerometerUpdate::default();
        assert!(!update.has(AccelerometerSource::Screen));
        assert!(!update.has(AccelerometerSource::AttachedKeyboard));
        assert!(!update.is_reading_stable(AccelerometerSource::Screen));
    }

    #[test]
    fn set_stores_the_reading_and_marks_it_present() {
        let mut update = AccelerometerUpdate::default();
        update.set(AccelerometerSource::AttachedKeyboard, 1.0, 2.0, 3.0);
        assert!(update.has(AccelerometerSource::AttachedKeyboard));
        assert!(!update.has(AccelerometerSource::Screen));
        let reading = update.get(AccelerometerSource::AttachedKeyboard);
        assert_eq!((1.0, 2.0, 3.0), (reading.x, reading.y, reading.z));
        assert_eq!(
            Vector3dF::new(1.0, 2.0, 3.0),
            update.get_vector(AccelerometerSource::AttachedKeyboard)
        );
    }

    #[test]
    fn stable_reading_is_close_to_gravity() {
        let mut update = AccelerometerUpdate::default();
        update.set(AccelerometerSource::Screen, 0.0, 0.0, 9.8);
        assert!(update.is_reading_stable(AccelerometerSource::Screen));
        update.set(AccelerometerSource::Screen, 0.0, 0.0, 20.0);
        assert!(!update.is_reading_stable(AccelerometerSource::Screen));
    }

    #[test]
    fn copy_keeps_all_readings() {
        let mut update = AccelerometerUpdate::default();
        update.set(AccelerometerSource::Screen, 0.0, 9.8, 0.0);
        let copy = update;
        assert_eq!(update, copy);
        assert!(copy.has(AccelerometerSource::Screen));
    }

    #[test]
    fn reset_clears_presence_and_values() {
        let mut update = AccelerometerUpdate::default();
        update.set(AccelerometerSource::Screen, 1.0, 2.0, 3.0);
        update.reset();
        assert!(!update.has(AccelerometerSource::Screen));
        assert_eq!(
            AccelerometerReading::default(),
            *update.get(AccelerometerSource::Screen)
        );
        assert_eq!(AccelerometerUpdate::default(), update);
    }
}
