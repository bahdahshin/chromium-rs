// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/ipc/common/surface_handle.h` for Linux, where Ozone provides
//! the accelerated widget.

use ui_gfx_s1::native_ui_types::{AcceleratedWidget, NULL_ACCELERATED_WIDGET};

/// `gpu::SurfaceHandle`: the accelerated widget.
pub type SurfaceHandle = AcceleratedWidget;

/// `gpu::kNullSurfaceHandle`.
pub const NULL_SURFACE_HANDLE: SurfaceHandle = NULL_ACCELERATED_WIDGET;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_surface_handle_is_zero() {
        assert_eq!(0, NULL_SURFACE_HANDLE);
    }
}
