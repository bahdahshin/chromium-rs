// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `base/version_info/channel.h`, the `version_info::Channel` enum. The
//! header is in no crate.

/// `version_info::Channel`: the release channel of a build.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum Channel {
    /// The channel cannot be determined.
    #[default]
    Unknown = 0,
    /// The canary channel.
    Canary = 1,
    /// The dev channel.
    Dev = 2,
    /// The beta channel.
    Beta = 3,
    /// The stable channel.
    Stable = 4,
}

impl Channel {
    /// `DEFAULT` is an alias for `UNKNOWN` in the C++ enum.
    pub const DEFAULT: Channel = Channel::Unknown;
}
