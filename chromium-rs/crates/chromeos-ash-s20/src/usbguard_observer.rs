// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/ash/components/dbus/usb/usbguard_observer`: the observer of the
//! policy decisions of usbguard-daemon.

use std::collections::BTreeMap;

/// `UsbguardObserver::Target`. Based on usbguard `enum class Target` in
/// `Library/public/usbguard/Rule.hpp`. Only `Allow` and `Block` are expected.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Target {
    #[default]
    Allow = 0,
    Block = 1,
    Reject = 2,
    Match = 3,
    Unknown = 4,
    Device = 5,
    Empty = 6,
    Invalid = 7,
}

/// `UsbguardObserver`. The C++ class derives from `base::CheckedObserver`; a
/// Rust observer is a trait object that the caller owns.
pub trait UsbguardObserver {
    /// `DevicePolicyChanged`: a USB device was connected, after its policy was
    /// decided.
    ///
    /// - `id`: the id of the device.
    /// - `target_old`: the state before the policy rules were applied. This is
    ///   usually `Block`, except for the signals sent when usbguard-daemon
    ///   starts.
    /// - `target_new`: the state after the policy rules were applied.
    /// - `device_rule`: the usbguard rule that matches the device.
    /// - `rule_id`: the id of that rule.
    /// - `attributes`: device information. The keys that may appear are
    ///   `hash`, `id` (VID:PID), `name`, `parent-hash`, `serial`, `via-port`
    ///   and `with-interface`.
    fn device_policy_changed(
        &mut self,
        id: u32,
        target_old: Target,
        target_new: Target,
        device_rule: &str,
        rule_id: u32,
        attributes: &BTreeMap<String, String>,
    );
}
