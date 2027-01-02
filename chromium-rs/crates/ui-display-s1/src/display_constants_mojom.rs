// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The wire types of `ui/display/mojom/display_constants.mojom`.
//!
//! The C++ build generates `display_constants.mojom.h` from the `.mojom` file.
//! `chromium-mojom` has no generated module for it, so the enums and the data
//! view are written here, with the values of the `.mojom` file. The names are
//! in Rust style. The `mojom_traits` module maps them to and from the types of
//! `ui-base-s1`.

/// `display.mojom.DisplayConnectionType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DisplayConnectionType {
    None = 0,
    Unknown = 1,
    Internal = 2,
    Vga = 4,
    Hdmi = 8,
    Dvi = 16,
    DisplayPort = 32,
    Network = 64,
}

/// `display.mojom.HDCPState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HdcpState {
    Undesired = 0,
    Desired = 1,
    Enabled = 2,
}

/// `display.mojom.ContentProtectionMethod`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ContentProtectionMethod {
    None = 0,
    HdcpType0 = 1,
    HdcpType1 = 2,
}

/// `display.mojom.PanelOrientation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PanelOrientation {
    Normal = 0,
    BottomUp = 1,
    LeftUp = 2,
    RightUp = 3,
}

/// `display.mojom.PrivacyScreenState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrivacyScreenState {
    Disabled = 0,
    Enabled = 1,
    DisabledLocked = 2,
    EnabledLocked = 3,
    NotSupported = 4,
}

/// `display.mojom.VariableRefreshRateState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VariableRefreshRateState {
    Disabled = 0,
    Enabled = 1,
    NotCapable = 2,
}

/// The data view of `display.mojom.ModesetFlags`, a struct with one `uint64`
/// field.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ModesetFlagsDataView {
    bitmask: u64,
}

impl ModesetFlagsDataView {
    /// A data view whose `bitmask` field is `bitmask`.
    pub fn new(bitmask: u64) -> Self {
        Self { bitmask }
    }

    /// The `bitmask` field.
    pub fn bitmask(&self) -> u64 {
        self.bitmask
    }
}
