// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/quick_start/quick_start_response_type.h` and
//! `.cc`.

use std::fmt;

/// The types of responses in Quick Start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QuickStartResponseType {
    Handshake,
    WifiCredentials,
    NotifySourceOfUpdate,
    BootstrapConfigurations,
    GetInfo,
    Assertion,
    BootstrapStateCancel,
    BootstrapStateComplete,
}

/// `operator<<(std::ostream&, QuickStartResponseType)`.
impl fmt::Display for QuickStartResponseType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Handshake => "Handshake",
            Self::WifiCredentials => "WifiCredentials",
            Self::NotifySourceOfUpdate => "NotifySourceOfUpdate",
            Self::BootstrapConfigurations => "BootstrapConfigurations",
            Self::GetInfo => "GetInfo",
            Self::Assertion => "Assertion",
            Self::BootstrapStateCancel => "BootstrapStateCancel",
            Self::BootstrapStateComplete => "BootstrapStateComplete",
        })
    }
}
