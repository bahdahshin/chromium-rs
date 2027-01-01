// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/sensor_info/sensor_types.{h,cc}`.

/// `ash::SensorLocation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SensorLocation {
    Lid,
    Base,
    Other,
}

/// `ash::SensorType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SensorType {
    LidAngle = 0,
    AccelerometerBase = 1,
    AccelerometerLid = 2,
    GyroscopeBase = 3,
    GyroscopeLid = 4,
}

/// `SensorType::kSensorTypeCount`.
pub const SENSOR_TYPE_COUNT: usize = 5;

impl SensorType {
    /// The index of this type in the reading array.
    fn index(self) -> usize {
        self as usize
    }
}

/// `ash::SensorReading`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SensorReading {
    /// The readings from this sensor.
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl SensorReading {
    /// `SensorReading(float x)`, for the lid angle sensor: `y` and `z` are NaN.
    pub fn from_lid_angle(x: f32) -> Self {
        Self {
            x,
            y: f32::NAN,
            z: f32::NAN,
        }
    }

    /// `SensorReading(float x, float y, float z)`.
    pub fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
}

/// `ash::SensorUpdate`: the last known reading of each sensor type.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SensorUpdate {
    data: [Option<SensorReading>; SENSOR_TYPE_COUNT],
}

impl SensorUpdate {
    /// `has`: true if `source` has a valid value in this update.
    pub fn has(&self, source: SensorType) -> bool {
        self.get(source).is_some()
    }

    /// `get`: the last known value for `source`.
    pub fn get(&self, source: SensorType) -> &Option<SensorReading> {
        &self.data[source.index()]
    }

    /// `GetReadingAsVector`: the reading as a vector. The lid angle has one
    /// element; the others have x, y and z. A missing reading is zeros.
    pub fn get_reading_as_vector(&self, source: SensorType) -> Vec<f32> {
        let reading = self.get(source);
        if source == SensorType::LidAngle {
            return vec![reading.map_or(0.0, |reading| reading.x)];
        }
        match reading {
            Some(reading) => vec![reading.x, reading.y, reading.z],
            None => vec![0.0, 0.0, 0.0],
        }
    }

    /// `Set(source, x, y, z)`: for the accelerometers and the gyroscopes. Panics
    /// if `source` is the lid angle, as `CHECK_NE` does.
    pub fn set_xyz(&mut self, source: SensorType, x: f32, y: f32, z: f32) {
        assert_ne!(source, SensorType::LidAngle);
        self.data[source.index()] = Some(SensorReading::new(x, y, z));
    }

    /// `Set(source, x)`: for the lid angle. `source` must be the lid angle,
    /// which is checked in debug builds only, as `DCHECK_EQ` does.
    pub fn set_lid_angle(&mut self, source: SensorType, x: f32) {
        debug_assert_eq!(source, SensorType::LidAngle);
        self.data[source.index()] = Some(SensorReading::from_lid_angle(x));
    }

    /// `Reset`: clears every reading.
    pub fn reset(&mut self) {
        self.data = [None; SENSOR_TYPE_COUNT];
    }
}

/// `ash::SensorObserver`: gets the updates that the sensor provider collects.
/// The C++ method is not const, so an observer that keeps state uses interior
/// mutability. That lets the observer sit in a shared observer list.
pub trait SensorObserver {
    /// `OnSensorUpdated`.
    fn on_sensor_updated(&self, update: &SensorUpdate);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lid_angle_reading_has_nan_for_the_other_axes() {
        let reading = SensorReading::from_lid_angle(90.0);
        assert_eq!(90.0, reading.x);
        assert!(reading.y.is_nan());
        assert!(reading.z.is_nan());
    }

    #[test]
    fn missing_readings_are_zero_vectors() {
        let update = SensorUpdate::default();
        assert!(!update.has(SensorType::LidAngle));
        assert_eq!(
            vec![0.0],
            update.get_reading_as_vector(SensorType::LidAngle)
        );
        assert_eq!(
            vec![0.0, 0.0, 0.0],
            update.get_reading_as_vector(SensorType::GyroscopeBase)
        );
    }

    #[test]
    fn set_and_read_back_xyz() {
        let mut update = SensorUpdate::default();
        update.set_xyz(SensorType::AccelerometerLid, 1.0, 2.0, 3.0);
        assert!(update.has(SensorType::AccelerometerLid));
        assert!(!update.has(SensorType::AccelerometerBase));
        assert_eq!(
            vec![1.0, 2.0, 3.0],
            update.get_reading_as_vector(SensorType::AccelerometerLid)
        );
        assert_eq!(
            Some(SensorReading::new(1.0, 2.0, 3.0)),
            *update.get(SensorType::AccelerometerLid)
        );
    }

    #[test]
    fn set_and_read_back_lid_angle() {
        let mut update = SensorUpdate::default();
        update.set_lid_angle(SensorType::LidAngle, 45.0);
        assert_eq!(
            vec![45.0],
            update.get_reading_as_vector(SensorType::LidAngle)
        );
    }

    #[test]
    #[should_panic]
    fn set_xyz_rejects_the_lid_angle() {
        let mut update = SensorUpdate::default();
        update.set_xyz(SensorType::LidAngle, 1.0, 2.0, 3.0);
    }

    #[test]
    fn reset_clears_all_readings() {
        let mut update = SensorUpdate::default();
        update.set_xyz(SensorType::GyroscopeLid, 1.0, 2.0, 3.0);
        update.set_lid_angle(SensorType::LidAngle, 10.0);
        update.reset();
        assert!(!update.has(SensorType::GyroscopeLid));
        assert!(!update.has(SensorType::LidAngle));
        assert_eq!(SensorUpdate::default(), update);
    }

    #[derive(Default)]
    struct Recorder(std::cell::RefCell<Vec<bool>>);

    impl SensorObserver for Recorder {
        fn on_sensor_updated(&self, update: &SensorUpdate) {
            self.0
                .borrow_mut()
                .push(update.has(SensorType::GyroscopeBase));
        }
    }

    #[test]
    fn observer_receives_the_update() {
        let recorder = Recorder::default();
        let mut update = SensorUpdate::default();
        recorder.on_sensor_updated(&update);
        update.set_xyz(SensorType::GyroscopeBase, 0.0, 0.0, 0.0);
        recorder.on_sensor_updated(&update);
        assert_eq!(vec![false, true], *recorder.0.borrow());
    }

    #[test]
    fn sensor_type_count_matches_the_enum() {
        assert_eq!(SENSOR_TYPE_COUNT, SensorType::GyroscopeLid as usize + 1);
    }
}
