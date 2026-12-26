// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/on_device_model/public/cpp/capabilities.h`.

use std::collections::BTreeSet;

/// Minimum VRAM, in MB, for audio input.
pub const AUDIO_VRAM_MIN_MB: i32 = 6144;

/// `on_device_model::CapabilityFlags`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CapabilityFlags {
    ImageInput,
    AudioInput,
    ToolUse,
    Thinking,
}

impl CapabilityFlags {
    /// `kMinValue`.
    pub const MIN_VALUE: Self = Self::ImageInput;
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Thinking;
}

/// `on_device_model::Capabilities`: a set of [`CapabilityFlags`]. C++ uses
/// `base::EnumSet`, which the Rust port replaces with a `BTreeSet`.
pub type Capabilities = BTreeSet<CapabilityFlags>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flag_range_and_set() {
        assert_eq!(CapabilityFlags::MIN_VALUE, CapabilityFlags::ImageInput);
        assert_eq!(CapabilityFlags::MAX_VALUE, CapabilityFlags::Thinking);
        let mut caps = Capabilities::new();
        caps.insert(CapabilityFlags::ToolUse);
        assert!(caps.contains(&CapabilityFlags::ToolUse));
        assert_eq!(AUDIO_VRAM_MIN_MB, 6144);
    }
}
