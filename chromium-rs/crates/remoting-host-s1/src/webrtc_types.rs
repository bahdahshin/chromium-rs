// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The webrtc types that `remoting/host` uses: `DesktopSize`,
//! `DesktopVector`, `ScreenId` and `DesktopCaptureOptions`. Ports nothing
//! itself: webrtc is not ported, and its sources are not in the tree.
//!
//! The `mojom` types `DesktopSize` and `DesktopVector` in chromium-mojom are
//! wire structs without methods, and they have no capture option fields, so
//! this module has its own small versions with the members this slice calls.
//! Method behaviour follows what the C++ callers expect from webrtc. webrtc's
//! headers are not in the source tree, so these rules are not checked against
//! webrtc.

/// `webrtc::ScreenId`, an `int64_t`.
pub type ScreenId = i64;

/// `webrtc::kFullDesktopScreenId`. The value -1 is taken from webrtc and was
/// not checked against its header.
pub const FULL_DESKTOP_SCREEN_ID: ScreenId = -1;

/// `webrtc::DesktopSize`: a width and a height in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DesktopSize {
    width: i32,
    height: i32,
}

impl DesktopSize {
    pub const fn new(width: i32, height: i32) -> Self {
        Self { width, height }
    }

    pub fn width(&self) -> i32 {
        self.width
    }

    pub fn height(&self) -> i32 {
        self.height
    }

    /// True if the width or the height is zero or negative.
    pub fn is_empty(&self) -> bool {
        self.width <= 0 || self.height <= 0
    }

    /// `equals`: the same width and height.
    pub fn equals(&self, other: &DesktopSize) -> bool {
        self == other
    }
}

/// `webrtc::DesktopVector`: a point or an offset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DesktopVector {
    x: i32,
    y: i32,
}

impl DesktopVector {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    pub fn x(&self) -> i32 {
        self.x
    }

    pub fn y(&self) -> i32 {
        self.y
    }

    /// True if both components are zero.
    pub fn is_zero(&self) -> bool {
        self.x == 0 && self.y == 0
    }

    /// `equals`: the same components.
    pub fn equals(&self, other: &DesktopVector) -> bool {
        self == other
    }

    /// `subtract`: component-wise difference. Overflow saturates.
    pub fn subtract(&self, other: &DesktopVector) -> DesktopVector {
        DesktopVector {
            x: self.x.saturating_sub(other.x),
            y: self.y.saturating_sub(other.y),
        }
    }
}

/// The fields of `webrtc::DesktopCaptureOptions` that `remoting/host` sets or
/// reads on Linux. The webrtc defaults are not in the tree, so
/// [`DesktopCaptureOptions::create_default`] returns the all-false defaults.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DesktopCaptureOptions {
    /// `detect_updated_region()`.
    pub detect_updated_region: bool,
    /// `allow_pipewire()`. Set on Linux builds with pipewire.
    pub allow_pipewire: bool,
    /// `pipewire_use_damage_region()`.
    pub pipewire_use_damage_region: bool,
    /// `allow_sck_capturer()`. Only the Apple capturer sets it.
    pub allow_sck_capturer: bool,
}

impl DesktopCaptureOptions {
    /// `DesktopCaptureOptions::CreateDefault()`, with the defaults of
    /// [`DesktopCaptureOptions::default`].
    pub fn create_default() -> Self {
        Self::default()
    }
}
