// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `version_info::Channel` (`base/version_info/channel.h`).
//!
//! No crate in the workspace has this enum, and the header only holds the enum.
//! The seed code needs the values, so they are here. They are the values of the
//! C++ enum.

/// The release channel of the browser.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Channel {
    Unknown = 0,
    Canary = 1,
    Dev = 2,
    Beta = 3,
    Stable = 4,
}

impl Channel {
    /// `Channel::DEFAULT`, an alias for [`Channel::Unknown`] in C++.
    pub const DEFAULT: Channel = Channel::Unknown;
}
