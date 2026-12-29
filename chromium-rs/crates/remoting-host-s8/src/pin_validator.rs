// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/setup/pin_validator.h` and `.cc`.

/// `IsPinValid()`: a PIN has at least six bytes, and each byte is an ASCII
/// digit. A PIN longer than six digits is valid.
pub fn is_pin_valid(pin: &[u8]) -> bool {
    if pin.len() < 6 {
        return false;
    }
    pin.iter().all(|c| c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal() {
        assert!(is_pin_valid(b"123456"));
    }

    #[test]
    fn short() {
        assert!(!is_pin_valid(b"12345"));
    }

    #[test]
    fn long() {
        assert!(is_pin_valid(b"1234567"));
    }

    #[test]
    fn bad_character() {
        assert!(!is_pin_valid(b"12345/"));
        assert!(!is_pin_valid(b"123456/"));
        assert!(!is_pin_valid(b"/123456"));
        assert!(!is_pin_valid(b"12345:"));
        assert!(!is_pin_valid(b"123456:"));
        assert!(!is_pin_valid(b":123456"));
        assert!(!is_pin_valid(b"12345a"));
        assert!(!is_pin_valid(b"123456a"));
        assert!(!is_pin_valid(b"a123456"));
    }
}
