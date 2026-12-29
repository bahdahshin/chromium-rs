// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/public/cpp/generic_sensor/sensor_reading.h` and `.cc`.
//!
//! The C++ `SensorReading` is a union, so that each sensor type reads the same
//! memory as `SensorReadingRaw`. Here the union is `SensorReading`, which holds
//! the raw values. Its typed views are copied in and out, and they use the same
//! field positions as the C++ union.

/// `device::SensorReadingRaw::kValuesCount`.
pub const SENSOR_READING_VALUES_COUNT: usize = 4;

/// `device::SensorReadingField`: one field of a reading.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SensorReadingField<T> {
    value: T,
}

impl<T> SensorReadingField<T> {
    /// `SensorReadingField(Data value)`.
    pub fn new(value: T) -> Self {
        Self { value }
    }

    /// `value() const`.
    pub fn value(&self) -> &T {
        &self.value
    }

    /// `value()`: the value, to be changed in place.
    pub fn value_mut(&mut self) -> &mut T {
        &mut self.value
    }

    /// `operator=(Data value)`.
    pub fn assign(&mut self, value: T) {
        self.value = value;
    }
}

/// `device::SensorReadingBase`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SensorReadingBase {
    pub timestamp: SensorReadingField<f64>,
}

/// `device::SensorReadingRaw`: a timestamp and four values.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SensorReadingRaw {
    pub timestamp: SensorReadingField<f64>,
    pub values: [SensorReadingField<f64>; SENSOR_READING_VALUES_COUNT],
}

/// `device::SensorReadingSingle`: a timestamp and one value.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SensorReadingSingle {
    pub timestamp: SensorReadingField<f64>,
    pub value: SensorReadingField<f64>,
}

/// `device::SensorReadingXYZ`: a timestamp and three values.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SensorReadingXYZ {
    pub timestamp: SensorReadingField<f64>,
    pub x: SensorReadingField<f64>,
    pub y: SensorReadingField<f64>,
    pub z: SensorReadingField<f64>,
}

/// `device::SensorReadingQuat`: a timestamp and four values.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SensorReadingQuat {
    pub timestamp: SensorReadingField<f64>,
    pub x: SensorReadingField<f64>,
    pub y: SensorReadingField<f64>,
    pub z: SensorReadingField<f64>,
    pub w: SensorReadingField<f64>,
}

/// `device::SensorReading`: the union of the reading types, held as
/// `SensorReadingRaw`. Each view below reads the first fields of `values`, as
/// the C++ union does.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SensorReading {
    raw: SensorReadingRaw,
}

impl SensorReading {
    /// `SensorReading()`: the raw reading, all zero.
    pub fn new() -> Self {
        Self::default()
    }

    /// `raw`.
    pub fn raw(&self) -> &SensorReadingRaw {
        &self.raw
    }

    /// `timestamp()`.
    pub fn timestamp(&self) -> f64 {
        *self.raw.timestamp.value()
    }

    /// The `als` view (ambient light): one value.
    pub fn als(&self) -> SensorReadingSingle {
        SensorReadingSingle {
            timestamp: self.raw.timestamp,
            value: self.raw.values[0],
        }
    }

    /// Sets the `als` view.
    pub fn set_als(&mut self, als: SensorReadingSingle) {
        self.raw.timestamp = als.timestamp;
        self.raw.values[0] = als.value;
    }

    /// The `accel`, `gyro`, `magn` and `orientation_euler` views: three values.
    pub fn xyz(&self) -> SensorReadingXYZ {
        SensorReadingXYZ {
            timestamp: self.raw.timestamp,
            x: self.raw.values[0],
            y: self.raw.values[1],
            z: self.raw.values[2],
        }
    }

    /// Sets the three-value view. The fourth value is left as it is, as in the
    /// C++ union.
    pub fn set_xyz(&mut self, xyz: SensorReadingXYZ) {
        self.raw.timestamp = xyz.timestamp;
        self.raw.values[0] = xyz.x;
        self.raw.values[1] = xyz.y;
        self.raw.values[2] = xyz.z;
    }

    /// The `orientation_quat` view: four values.
    pub fn quat(&self) -> SensorReadingQuat {
        SensorReadingQuat {
            timestamp: self.raw.timestamp,
            x: self.raw.values[0],
            y: self.raw.values[1],
            z: self.raw.values[2],
            w: self.raw.values[3],
        }
    }

    /// Sets the four-value view.
    pub fn set_quat(&mut self, quat: SensorReadingQuat) {
        self.set_xyz(SensorReadingXYZ {
            timestamp: quat.timestamp,
            x: quat.x,
            y: quat.y,
            z: quat.z,
        });
        self.raw.values[3] = quat.w;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_reading_is_zero() {
        let reading = SensorReading::new();
        assert_eq!(reading.timestamp(), 0.0);
        assert_eq!(reading.raw().values[3], SensorReadingField::new(0.0));
    }

    #[test]
    fn xyz_view_shares_fields_with_raw_values() {
        let mut reading = SensorReading::new();
        reading.set_xyz(SensorReadingXYZ {
            timestamp: SensorReadingField::new(5.0),
            x: SensorReadingField::new(1.0),
            y: SensorReadingField::new(2.0),
            z: SensorReadingField::new(3.0),
        });
        assert_eq!(reading.timestamp(), 5.0);
        assert_eq!(reading.raw().values[2], SensorReadingField::new(3.0));
        assert_eq!(reading.als().value, SensorReadingField::new(1.0));
    }

    #[test]
    fn quat_view_sets_w_and_keeps_it_for_xyz() {
        let mut reading = SensorReading::new();
        reading.set_quat(SensorReadingQuat {
            timestamp: SensorReadingField::new(1.0),
            x: SensorReadingField::new(0.1),
            y: SensorReadingField::new(0.2),
            z: SensorReadingField::new(0.3),
            w: SensorReadingField::new(0.9),
        });
        assert_eq!(reading.quat().w, SensorReadingField::new(0.9));
        reading.set_xyz(SensorReadingXYZ::default());
        assert_eq!(reading.quat().w, SensorReadingField::new(0.9));
    }

    #[test]
    fn field_assignment_and_value_access() {
        let mut field = SensorReadingField::new(1.5);
        *field.value_mut() += 1.0;
        assert_eq!(*field.value(), 2.5);
        field.assign(-3.0);
        assert_eq!(*field.value(), -3.0);
    }
}
