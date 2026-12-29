// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/overlay_transform.h`.

/// `gfx::OverlayTransform`: a flip and rotation applied to an overlay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum OverlayTransform {
    #[default]
    Invalid = 0,
    None,
    FlipHorizontal,
    FlipVertical,
    RotateClockwise90,
    RotateClockwise180,
    RotateClockwise270,
    /// For these two, flip first, rotate second.
    FlipVerticalClockwise90,
    FlipVerticalClockwise270,
}

/// `OVERLAY_TRANSFORM_LAST`: the last value of [`OverlayTransform`].
pub const OVERLAY_TRANSFORM_LAST: OverlayTransform = OverlayTransform::FlipVerticalClockwise270;
