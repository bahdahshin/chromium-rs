// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/common/webgpu_cmd_enums.h`.

/// `gpu::webgpu::PowerPreference`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum PowerPreference {
    LowPower = 0,
    HighPerformance = 1,
    Default = 2,
}

/// `kNumPowerPreferences`: the number of power preferences.
pub const NUM_POWER_PREFERENCES: u32 = 3;

/// `gpu::webgpu::DawnReturnDataType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum DawnReturnDataType {
    DawnCommands = 0,
    RequestedDawnAdapterProperties = 1,
    RequestedDeviceReturnInfo = 2,
}

/// `kNumDawnReturnDataType`: the number of return data types.
pub const NUM_DAWN_RETURN_DATA_TYPE: u32 = 3;

/// `WEBGPU_MAILBOX_NONE`: no mailbox flags.
pub const WEBGPU_MAILBOX_NONE: u32 = 0;
/// `WEBGPU_MAILBOX_DISCARD`: the mailbox contents may be discarded.
pub const WEBGPU_MAILBOX_DISCARD: u32 = 1 << 0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_cpp_enums() {
        assert_eq!(PowerPreference::LowPower as u32, 0);
        assert_eq!(PowerPreference::HighPerformance as u32, 1);
        assert_eq!(PowerPreference::Default as u32, 2);
        assert_eq!(NUM_POWER_PREFERENCES, 3);
        assert_eq!(DawnReturnDataType::DawnCommands as u32, 0);
        assert_eq!(NUM_DAWN_RETURN_DATA_TYPE, 3);
        assert_eq!(WEBGPU_MAILBOX_DISCARD, 1);
    }
}
