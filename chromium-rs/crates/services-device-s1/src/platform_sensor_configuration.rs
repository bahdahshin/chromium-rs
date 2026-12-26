// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/public/cpp/generic_sensor/platform_sensor_configuration.h`
//! and `.cc`.

/// `device::PlatformSensorConfiguration`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlatformSensorConfiguration {
    /// 1 Hz by default.
    frequency: f64,
}

impl Default for PlatformSensorConfiguration {
    /// `PlatformSensorConfiguration()`: 1 Hz.
    fn default() -> Self {
        Self { frequency: 1.0 }
    }
}

impl PlatformSensorConfiguration {
    /// `PlatformSensorConfiguration(double frequency)`. The frequency must be
    /// greater than zero (DCHECK).
    pub fn new(frequency: f64) -> Self {
        debug_assert!(frequency > 0.0);
        Self { frequency }
    }

    /// `frequency()`.
    pub fn frequency(&self) -> f64 {
        self.frequency
    }

    /// `set_frequency()`. The frequency must be greater than zero (DCHECK) and
    /// is checked against the value before it is replaced, as in the C++.
    pub fn set_frequency(&mut self, frequency: f64) {
        debug_assert!(self.frequency > 0.0);
        self.frequency = frequency;
    }

    /// `operator>`. Only the frequency is compared.
    pub fn greater_than(&self, other: &Self) -> bool {
        self.frequency() > other.frequency()
    }
}
