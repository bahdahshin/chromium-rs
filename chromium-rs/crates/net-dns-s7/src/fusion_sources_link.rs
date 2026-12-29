// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The link from a fusion algorithm to the sensor that owns it. In C++ the
//! algorithm keeps a raw pointer `fusion_sensor_`, which is set by
//! `set_fusion_sensor()`. Here the fused sensor gives the algorithm a weak
//! reference to its [`FusionSources`], which is what the algorithm calls.

use std::rc::{Rc, Weak};

use chromium_mojom::services::device::public::mojom::sensor::SensorType;
use services_device_s4::platform_sensor_fusion::FusionSources;
use services_on_device_model_s1::sensor_reading::SensorReading;

/// The weak link to the sensor that owns the algorithm.
#[derive(Default)]
pub(crate) struct SourcesLink {
    sources: Option<Weak<dyn FusionSources>>,
}

impl SourcesLink {
    /// Sets the link. Used by `FusionAlgorithm::attach_sources`.
    pub(crate) fn attach(&mut self, sources: Weak<dyn FusionSources>) {
        self.sources = Some(sources);
    }

    /// `DCHECK(fusion_sensor_)` and the sensor itself.
    ///
    /// # Panics
    ///
    /// If no sensor is attached, or if the sensor that owns the algorithm has
    /// been dropped. The C++ `DCHECK` also fails for the first case. The second
    /// cannot happen while the sensor is calling its algorithm.
    pub(crate) fn sources(&self) -> Rc<dyn FusionSources> {
        self.sources
            .as_ref()
            .and_then(Weak::upgrade)
            .expect("a fusion algorithm has its fused sensor")
    }
}

/// `fusion_sensor_->GetSourceReading(sensor_type, &reading)`: `None` if the
/// source has no reading.
pub(crate) fn source_reading(
    sources: &dyn FusionSources,
    sensor_type: SensorType,
) -> Option<SensorReading> {
    let mut reading = SensorReading::new();
    if sources.get_source_reading(sensor_type, &mut reading) {
        Some(reading)
    } else {
        None
    }
}
