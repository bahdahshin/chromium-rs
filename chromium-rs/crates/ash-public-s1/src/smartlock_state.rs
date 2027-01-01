// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The state of Smart Lock, `ash/public/cpp/smartlock_state.h`.

use std::fmt;

/// The state of Smart Lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SmartLockState {
    /// Smart Lock Feature is disabled.
    Disabled,
    /// Screen is not locked.
    Inactive,
    /// Smart Lock unavailable because Bluetooth is disabled.
    BluetoothDisabled,
    /// A phone eligible to unlock the local device is found, but it does not have
    /// a lock screen enabled and therefore cannot unlock the local device.
    PhoneNotLockable,
    /// No phones eligible to unlock the local device can be found.
    PhoneNotFound,
    /// Currently establishing a connection to phone.
    ConnectingToPhone,
    /// A phone eligible to unlock the local device is found, but it cannot be
    /// authenticated.
    PhoneNotAuthenticated,
    /// An eligible phone is found, but is both locked and too distant (signal
    /// strength is too low, indicating that the phone is ~30+ feet away and is
    /// therefore not allowed to unlock the device).
    PhoneFoundLockedAndDistant,
    /// An eligible phone is found and is close enough, but is locked and cannot
    /// unlock the local device.
    PhoneFoundLockedAndProximate,
    /// An eligible phone is found and is unlocked, but is too distant to unlock
    /// the local device.
    PhoneFoundUnlockedAndDistant,
    /// Phone is authenticated, and the local device can be unlocked.
    PhoneAuthenticated,
    /// The primary user profile is either in the background or this user is a
    /// secondary user profile.
    PrimaryUserAbsent,
}

impl fmt::Display for SmartLockState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Self::Inactive => "[inactive]",
            Self::Disabled => "[disabled]",
            Self::BluetoothDisabled => "[bluetooth disabled]",
            Self::ConnectingToPhone => "[connecting to phone]",
            Self::PhoneNotFound => "[phone not found]",
            Self::PhoneNotAuthenticated => "[phone not authenticated]",
            Self::PhoneFoundLockedAndProximate => "[phone locked and proximate]",
            Self::PhoneNotLockable => "[phone not lockable]",
            Self::PhoneFoundUnlockedAndDistant => "[phone unlocked and distant]",
            Self::PhoneFoundLockedAndDistant => "[phone locked and distant]",
            Self::PhoneAuthenticated => "[phone authenticated]",
            Self::PrimaryUserAbsent => "[primary user absent]",
        };
        f.write_str(s)
    }
}
