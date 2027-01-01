// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/mojom/gpu_extra_info_mojom_traits.h` and `.cc`: the mojom
//! `StructTraits` of `gfx::ANGLEFeature` and `gfx::GpuExtraInfo`.
//!
//! The generated data views of `gpu_extra_info.mojom` are not in this crate.
//! The reads that `Read` makes are the traits [`AngleFeatureDataView`] and
//! [`GpuExtraInfoDataView`]. A read that fails gives `None`, as the C++ `Read`
//! returns false, and the whole message is then rejected.

use ui_gfx_s8::gpu_extra_info::{AngleFeature, AngleFeatures, GpuExtraInfo};

/// The reads of `gfx::mojom::ANGLEFeatureDataView` that `Read` makes.
pub trait AngleFeatureDataView {
    /// `ReadName(&out->name)`. `None` if the field is invalid.
    fn read_name(&self) -> Option<String>;

    /// `ReadCategory(&out->category)`. `None` if the field is invalid.
    fn read_category(&self) -> Option<String>;

    /// `ReadStatus(&out->status)`. `None` if the field is invalid.
    fn read_status(&self) -> Option<String>;
}

/// The reads of `gfx::mojom::GpuExtraInfoDataView` that `Read` makes.
pub trait GpuExtraInfoDataView {
    /// The data view of one ANGLE feature.
    type AngleFeature: AngleFeatureDataView;

    /// `ReadAngleFeatures(&out->angle_features)`: each element is then read
    /// with [`read_angle_feature`]. `None` if the array is invalid.
    fn read_angle_features(&self) -> Option<Vec<Self::AngleFeature>>;
}

/// `StructTraits<gfx::mojom::ANGLEFeatureDataView, gfx::ANGLEFeature>::Read`.
pub fn read_angle_feature(data: &impl AngleFeatureDataView) -> Option<AngleFeature> {
    let name = data.read_name()?;
    let category = data.read_category()?;
    let status = data.read_status()?;
    Some(AngleFeature {
        name,
        category,
        status,
    })
}

/// `StructTraits<gfx::mojom::GpuExtraInfoDataView, gfx::GpuExtraInfo>::Read`.
/// The C++ code sets only `angle_features`; the other fields keep their
/// defaults.
pub fn read_gpu_extra_info(data: &impl GpuExtraInfoDataView) -> Option<GpuExtraInfo> {
    let views = data.read_angle_features()?;
    let angle_features: AngleFeatures = views
        .iter()
        .map(read_angle_feature)
        .collect::<Option<AngleFeatures>>()?;
    Some(GpuExtraInfo {
        angle_features,
        ..GpuExtraInfo::default()
    })
}

/// `StructTraits<gfx::mojom::ANGLEFeatureDataView, gfx::ANGLEFeature>::name`.
pub fn name(input: &AngleFeature) -> &str {
    &input.name
}

/// `StructTraits<gfx::mojom::ANGLEFeatureDataView, gfx::ANGLEFeature>::category`.
pub fn category(input: &AngleFeature) -> &str {
    &input.category
}

/// `StructTraits<gfx::mojom::ANGLEFeatureDataView, gfx::ANGLEFeature>::status`.
pub fn status(input: &AngleFeature) -> &str {
    &input.status
}

/// `StructTraits<gfx::mojom::GpuExtraInfoDataView, gfx::GpuExtraInfo>::angle_features`.
pub fn angle_features(input: &GpuExtraInfo) -> &AngleFeatures {
    &input.angle_features
}

#[cfg(test)]
mod tests;
