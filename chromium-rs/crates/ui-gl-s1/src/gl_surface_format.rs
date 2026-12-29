// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/gl_surface_format.h` and `.cc`: the surface format properties that
//! depend on the GL surface implementation.

/// Expresses surface format properties that may vary depending on the
/// underlying GL surface implementation or specific usage scenarios.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GlSurfaceFormat {
    is_565: bool,
}

impl GlSurfaceFormat {
    /// The default surface format. The default pixel format is RGBA8888.
    pub fn new() -> Self {
        Self::default()
    }

    /// Selects a preference of RGB565.
    pub fn set_rgb565(&mut self) {
        self.is_565 = true;
    }

    pub fn is_rgb565(&self) -> bool {
        self.is_565
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_rgba8888_and_rgb565_is_selected_by_setter() {
        let mut format = GlSurfaceFormat::new();
        assert!(!format.is_rgb565());
        format.set_rgb565();
        assert!(format.is_rgb565());
        let copy = format.clone();
        assert!(copy.is_rgb565());
    }
}
