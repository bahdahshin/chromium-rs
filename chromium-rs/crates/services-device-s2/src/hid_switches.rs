// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/public/cpp/hid/hid_switches.h` and `hid_switches.cc`.

/// `switches::kDisableHidBlocklist`.
pub const DISABLE_HID_BLOCKLIST: &str = "disable-hid-blocklist";
/// `switches::kGcpwSigninSwitch`.
pub const GCPW_SIGNIN_SWITCH: &str = "gcpw-signin";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_names() {
        assert_eq!(DISABLE_HID_BLOCKLIST, "disable-hid-blocklist");
        assert_eq!(GCPW_SIGNIN_SWITCH, "gcpw-signin");
    }
}
