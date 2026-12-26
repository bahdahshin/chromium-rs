// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/generic_sensor/platform_sensor_fusion_algorithm.h`
//! and `.cc`.
//!
//! The C++ class is abstract: subclasses override `GetFusedDataInternal()`, and
//! may override `SetFrequency()` and `Reset()`. The state that the base class
//! keeps is `PlatformSensorFusionAlgorithmBase`. The virtual methods are the
//! trait `PlatformSensorFusionAlgorithm`, with the C++ defaults as default
//! methods.
//!
//! `PlatformSensorFusion` is the class that owns the algorithm. It is in
//! `services/device/generic_sensor/platform_sensor_fusion.h`, which no crate
//! has. The algorithm keeps a `Weak` pointer to it, which is the non-owning
//! raw pointer of the C++. The trait has no methods, because this file never
//! calls the sensor.

use std::collections::BTreeSet;
use std::rc::Weak;

use chromium_mojom::services::device::public::mojom::sensor::SensorType;
use services_on_device_model_s1::sensor_reading::SensorReading;

/// `device::PlatformSensorFusion`. Only referred to, never called, here.
pub trait PlatformSensorFusion {}

/// The state of `PlatformSensorFusionAlgorithm` that the base class keeps.
pub struct PlatformSensorFusionAlgorithmBase {
    /// Default threshold for comparing SensorReading values.
    threshold: f64,
    /// `fusion_sensor_`: the sensor that owns the algorithm.
    fusion_sensor: Option<Weak<dyn PlatformSensorFusion>>,
    fused_type: SensorType,
    source_types: BTreeSet<SensorType>,
}

impl PlatformSensorFusionAlgorithmBase {
    /// `PlatformSensorFusionAlgorithm(fused_type, source_types)`. The source
    /// types must not be empty (DCHECK).
    pub fn new(fused_type: SensorType, source_types: BTreeSet<SensorType>) -> Self {
        debug_assert!(!source_types.is_empty());
        Self {
            // 0.1 by default; set_threshold() changes it.
            threshold: 0.1,
            fusion_sensor: None,
            fused_type,
            source_types,
        }
    }
}

/// `device::PlatformSensorFusionAlgorithm`.
pub trait PlatformSensorFusionAlgorithm {
    /// The base state, which every implementation holds.
    fn base(&self) -> &PlatformSensorFusionAlgorithmBase;

    /// The base state, for changing it.
    fn base_mut(&mut self) -> &mut PlatformSensorFusionAlgorithmBase;

    /// `GetFusedDataInternal()`: computes the fused reading for a change of
    /// `which_sensor_changed`. Returns whether `fused_reading` is valid.
    fn get_fused_data_internal(
        &mut self,
        which_sensor_changed: SensorType,
        fused_reading: &mut SensorReading,
    ) -> bool;

    /// `SetFrequency()`: the frequency at which the platform delivers data. It
    /// might be needed, for example, for the cut-off frequency of filters. The
    /// default does nothing.
    fn set_frequency(&mut self, _frequency: f64) {}

    /// `Reset()`: called when the sensor is stopped. Algorithms that keep
    /// statistics clear them here. The default does nothing.
    fn reset(&mut self) {}

    /// `set_threshold()`.
    fn set_threshold(&mut self, threshold: f64) {
        self.base_mut().threshold = threshold;
    }

    /// `threshold()`.
    fn threshold(&self) -> f64 {
        self.base().threshold
    }

    /// `set_fusion_sensor()`.
    fn set_fusion_sensor(&mut self, fusion_sensor: Option<Weak<dyn PlatformSensorFusion>>) {
        self.base_mut().fusion_sensor = fusion_sensor;
    }

    /// `source_types()`.
    fn source_types(&self) -> &BTreeSet<SensorType> {
        &self.base().source_types
    }

    /// `fused_type()`.
    fn fused_type(&self) -> SensorType {
        self.base().fused_type
    }

    /// `GetFusedData()`: checks that `which_sensor_changed` is one of the
    /// source types (DCHECK), then calls `get_fused_data_internal()`.
    fn get_fused_data(
        &mut self,
        which_sensor_changed: SensorType,
        fused_reading: &mut SensorReading,
    ) -> bool {
        debug_assert!(self.base().source_types.contains(&which_sensor_changed));
        self.get_fused_data_internal(which_sensor_changed, fused_reading)
    }
}
