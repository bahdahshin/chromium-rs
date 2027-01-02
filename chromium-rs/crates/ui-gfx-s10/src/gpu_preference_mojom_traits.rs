// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/mojom/gpu_preference_mojom_traits.h`: the enum conversions of
//! `gl::GpuPreference` and its mojom enum.

use chromium_mojom::ui::gl::mojom::gpu_preference as mojom;
use ui_gl_s1::gpu_preference::GpuPreference;

/// `EnumTraits<GpuPreference>::ToMojom`.
pub fn gpu_preference_to_mojom(preference: GpuPreference) -> mojom::GpuPreference {
    match preference {
        GpuPreference::None => mojom::GpuPreference::kNone,
        GpuPreference::Default => mojom::GpuPreference::kDefault,
        GpuPreference::LowPower => mojom::GpuPreference::kLowPower,
        GpuPreference::HighPerformance => mojom::GpuPreference::kHighPerformance,
    }
}

/// `EnumTraits<GpuPreference>::FromMojom`.
pub fn gpu_preference_from_mojom(input: mojom::GpuPreference) -> GpuPreference {
    match input {
        mojom::GpuPreference::kNone => GpuPreference::None,
        mojom::GpuPreference::kDefault => GpuPreference::Default,
        mojom::GpuPreference::kLowPower => GpuPreference::LowPower,
        mojom::GpuPreference::kHighPerformance => GpuPreference::HighPerformance,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_every_value() {
        for preference in [
            GpuPreference::None,
            GpuPreference::Default,
            GpuPreference::LowPower,
            GpuPreference::HighPerformance,
        ] {
            assert_eq!(
                gpu_preference_from_mojom(gpu_preference_to_mojom(preference)),
                preference
            );
        }
    }
}
