// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/overlay_type.h`.

/// `gfx::OverlayType`: the strategy that promoted an overlay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum OverlayType {
    /// Simple overlay. No strategy was used to promote this.
    #[default]
    Simple = 0,
    /// Promoted overlays with specific strategies applied.
    Underlay,
    SingleOnTop,
    FullScreen,
}
