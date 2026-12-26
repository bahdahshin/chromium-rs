// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/quick_start/quick_start_message_type.h` and
//! `.cc`.

use std::fmt;

/// The types of Quick Start messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QuickStartMessageType {
    /// `secondDeviceAuthPayload` in the message.
    SecondDeviceAuthPayload,
    /// `bootstrapOptions` in the message.
    BootstrapOptions,
    /// `bootstrapConfiguration` in the message.
    BootstrapConfigurations,
    /// `quickStartPayload` in the message.
    QuickStartPayload,
    /// `bootstrapState` in the message.
    BootstrapState,
}

/// `operator<<(std::ostream&, QuickStartMessageType)`.
impl fmt::Display for QuickStartMessageType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::SecondDeviceAuthPayload => "SecondDeviceAuthPayload",
            Self::BootstrapOptions => "BootstrapOptions",
            Self::BootstrapConfigurations => "BootstrapConfigurations",
            Self::QuickStartPayload => "QuickStartPayload",
            Self::BootstrapState => "BootstrapState",
        })
    }
}
