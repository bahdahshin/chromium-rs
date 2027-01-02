// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/fcm/engine/checkin_info.h` and `checkin_info.cc`.

/// `fcm::CheckinInfo`: the Android ID and security token the server assigned.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CheckinInfo {
    /// Android ID of the device as assigned by the server.
    android_id: u64,
    /// Security token of the device as assigned by the server.
    secret: u64,
}

impl CheckinInfo {
    /// `CheckinInfo(uint64_t android_id, uint64_t secret)`.
    pub fn new(android_id: u64, secret: u64) -> Self {
        CheckinInfo { android_id, secret }
    }

    /// `IsValid`: `true` if both the Android ID and the secret are non-zero.
    pub fn is_valid(&self) -> bool {
        self.android_id != 0 && self.secret != 0
    }

    /// `Reset`: clears all check-in info back to the default state.
    pub fn reset(&mut self) {
        self.android_id = 0;
        self.secret = 0;
    }

    pub fn android_id(&self) -> u64 {
        self.android_id
    }

    pub fn set_android_id(&mut self, android_id: u64) {
        self.android_id = android_id;
    }

    pub fn secret(&self) -> u64 {
        self.secret
    }

    pub fn set_secret(&mut self, secret: u64) {
        self.secret = secret;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_valid() {
        let mut info = CheckinInfo::default();
        assert!(!info.is_valid());
        info.set_android_id(12345);
        assert!(!info.is_valid());
        info.set_secret(67890);
        assert!(info.is_valid());
        info.set_android_id(0);
        assert!(!info.is_valid());
    }

    #[test]
    fn reset() {
        let mut info = CheckinInfo::new(12345, 67890);
        assert!(info.is_valid());
        info.reset();
        assert!(!info.is_valid());
        assert_eq!(0, info.android_id());
        assert_eq!(0, info.secret());
    }
}
