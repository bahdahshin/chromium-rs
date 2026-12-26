// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/overlay_priority_hint.h`.

/// `gfx::OverlayPriorityHint`: how strongly a surface should be promoted to an
/// overlay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum OverlayPriorityHint {
    /// Overlay promotion is not necessary for this surface.
    #[default]
    None = 0,
    /// The overlay could be considered as a candidate for promotion.
    Regular,
    /// Low latency quad.
    LowLatencyCanvas,
    /// The overlay contains protected content and requires to be promoted to
    /// overlay.
    HardwareProtection,
    /// The overlay contains a video. Can be a candidate for promotion.
    Video,
}
