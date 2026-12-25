// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/angle_implementation.h`: the ANGLE back ends.

/// The ANGLE back end. The values are used in histograms, so they are fixed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ANGLEImplementation {
    #[default]
    None = 0,
    D3D11 = 1,
    OpenGL = 2,
    OpenGLES = 3,
    Null = 4,
    Vulkan = 5,
    SwiftShader = 6,
    Metal = 7,
    Default = 8,
    D3D11Warp = 9,
}

impl ANGLEImplementation {
    /// `kMaxValue`, the last value of the enum.
    pub const MAX_VALUE: ANGLEImplementation = ANGLEImplementation::D3D11Warp;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_fixed_for_histograms() {
        assert_eq!(ANGLEImplementation::None as u8, 0);
        assert_eq!(ANGLEImplementation::Default as u8, 8);
        assert_eq!(ANGLEImplementation::MAX_VALUE as u8, 9);
    }
}
