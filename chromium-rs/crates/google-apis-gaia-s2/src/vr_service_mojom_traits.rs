// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/vr/public/mojom/vr_service_mojom_traits.h`.
//!
//! The C++ specializes `mojo::StructTraits` for the VR id types, for
//! `RgbTupleF32` and for `Pose`. The generated mojom views and the VR types
//! (`PlaneId`, `MeshId`, `Pose`, ...) have no crate in this tree. The types
//! here hold what the traits call, and the views are traits that the
//! serializer implements. Each `StructTraits` specialization is a function.

use std::marker::PhantomData;

use ui_gfx_s3::geometry::quaternion::Quaternion;
use ui_gfx_s4::geometry::point3_f::Point3F;

/// An id of `device/vr/public/mojom` (`PlaneId`, `MeshId`, `AnchorId`,
/// `XrVisibilityMaskId`, `HitTestSubscriptionId`, `LayerId`). Its header is
/// not in this tree, so it is a trait: `get_unsafe_value` and the constructor
/// from the wire value.
pub trait VrId: Sized {
    /// `GetUnsafeValue()`.
    fn get_unsafe_value(&self) -> u64;

    /// The constructor `Foo(uint64_t)`.
    fn from_unsafe_value(value: u64) -> Self;
}

/// The `StructTraits` specialization of a VR id type, for
/// `mojom::PlaneIdDataView`, `mojom::MeshIdDataView`, and so on.
#[derive(Debug)]
pub struct IdTraits<T>(PhantomData<T>);

impl<T: VrId> IdTraits<T> {
    /// `id_value(const T&)`.
    pub fn id_value(id: &T) -> u64 {
        id.get_unsafe_value()
    }

    /// `Read(DataView, T* out)`: always succeeds.
    pub fn read(id_value: u64, out: &mut T) -> bool {
        *out = T::from_unsafe_value(id_value);
        true
    }
}

/// `device::RgbTupleF32`: a colour with red, green and blue components.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RgbTupleF32 {
    red: f32,
    green: f32,
    blue: f32,
}

impl RgbTupleF32 {
    /// `red()`.
    pub fn red(&self) -> f32 {
        self.red
    }

    /// `green()`.
    pub fn green(&self) -> f32 {
        self.green
    }

    /// `blue()`.
    pub fn blue(&self) -> f32 {
        self.blue
    }

    /// `set_red(float)`.
    pub fn set_red(&mut self, red: f32) {
        self.red = red;
    }

    /// `set_green(float)`.
    pub fn set_green(&mut self, green: f32) {
        self.green = green;
    }

    /// `set_blue(float)`.
    pub fn set_blue(&mut self, blue: f32) {
        self.blue = blue;
    }
}

/// `StructTraits<mojom::RgbTupleF32DataView, device::RgbTupleF32>`.
pub struct RgbTupleF32Traits;

impl RgbTupleF32Traits {
    /// `red(const RgbTupleF32&)`.
    pub fn red(rgba: &RgbTupleF32) -> f32 {
        rgba.red()
    }

    /// `green(const RgbTupleF32&)`.
    pub fn green(rgba: &RgbTupleF32) -> f32 {
        rgba.green()
    }

    /// `blue(const RgbTupleF32&)`.
    pub fn blue(rgba: &RgbTupleF32) -> f32 {
        rgba.blue()
    }

    /// `Read(DataView, RgbTupleF32* out)`: always succeeds.
    pub fn read(red: f32, green: f32, blue: f32, out: &mut RgbTupleF32) -> bool {
        out.set_red(red);
        out.set_green(green);
        out.set_blue(blue);
        true
    }
}

/// `device::Pose`: a position and an orientation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    position: Point3F,
    orientation: Quaternion,
}

impl Pose {
    /// `Pose(const gfx::Point3F&, const gfx::Quaternion&)`.
    pub fn new(position: Point3F, orientation: Quaternion) -> Self {
        Self {
            position,
            orientation,
        }
    }

    /// `position()`.
    pub fn position(&self) -> &Point3F {
        &self.position
    }

    /// `orientation()`.
    pub fn orientation(&self) -> &Quaternion {
        &self.orientation
    }
}

/// The reads of `mojom::PoseDataView` that `Read` uses. The serializer
/// implements them. Each returns false when the message is rejected.
pub trait PoseDataView {
    /// `ReadPosition(gfx::Point3F*)`.
    fn read_position(&self, out: &mut Point3F) -> bool;

    /// `ReadOrientation(gfx::Quaternion*)`.
    fn read_orientation(&self, out: &mut Quaternion) -> bool;
}

/// `StructTraits<mojom::PoseDataView, device::Pose>`.
pub struct PoseTraits;

impl PoseTraits {
    /// `position(const device::Pose&)`.
    pub fn position(pose: &Pose) -> &Point3F {
        pose.position()
    }

    /// `orientation(const device::Pose&)`.
    pub fn orientation(pose: &Pose) -> &Quaternion {
        pose.orientation()
    }

    /// `Read(PoseDataView, device::Pose* out)`. A rejected position or
    /// orientation rejects the whole pose and leaves `out` unchanged.
    pub fn read(data: &impl PoseDataView, out: &mut Pose) -> bool {
        let mut position = Point3F::default();
        if !data.read_position(&mut position) {
            return false;
        }
        let mut orientation = Quaternion::default();
        if !data.read_orientation(&mut orientation) {
            return false;
        }
        *out = Pose::new(position, orientation);
        true
    }
}
