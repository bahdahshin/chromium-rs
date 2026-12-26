// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/common/raster_cmd_enums.h`.

/// `gpu::raster::MsaaMode`. The values are sent in commands, so they keep the
/// C++ numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum MsaaMode {
    NoMsaa = 0,
    /// Legacy.
    Msaa = 1,
    /// New and improved.
    Dmsaa = 2,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_cpp_enum() {
        assert_eq!(MsaaMode::NoMsaa as u32, 0);
        assert_eq!(MsaaMode::Msaa as u32, 1);
        assert_eq!(MsaaMode::Dmsaa as u32, 2);
    }
}
