// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/gpu_preference.h`: the GPU preference and the display key.

/// On dual-GPU systems, expresses a preference for using the low power or high
/// performance GPU.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GpuPreference {
    None,
    #[default]
    Default,
    LowPower,
    HighPerformance,
}

impl GpuPreference {
    /// `kMaxValue`, the last value of the enum.
    pub const MAX_VALUE: GpuPreference = GpuPreference::HighPerformance;
}

/// Some clients may need to use the same GPU with a separate EGL display.
/// This enum is used to key individual EGL displays per-GPU.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DisplayKey {
    #[default]
    Default,
    SeparateEglDisplayForWebGlTesting,
}

impl DisplayKey {
    /// `kMaxValue`, the last value of the enum.
    pub const MAX_VALUE: DisplayKey = DisplayKey::SeparateEglDisplayForWebGlTesting;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_values_are_the_last_entries() {
        assert_eq!(GpuPreference::MAX_VALUE, GpuPreference::HighPerformance);
        assert_eq!(
            DisplayKey::MAX_VALUE,
            DisplayKey::SeparateEglDisplayForWebGlTesting
        );
        assert_eq!(DisplayKey::default(), DisplayKey::Default);
    }
}
