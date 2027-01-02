// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/platform/web_common.h`.
//!
//! The export macros (`BLINK_EXPORT`, `BLINK_PLATFORM_EXPORT`, `BLINK_MODULES_EXPORT`)
//! control symbol visibility in the C++ shared libraries. Rust crates have no such
//! symbols, so they are not ported.

/// `WebUChar32`: a Unicode code point.
pub type WebUChar32 = i32;
/// `WebUChar`: a UTF-16 code unit.
pub type WebUChar = u16;
/// `WebLChar`: a Latin-1 code unit.
pub type WebLChar = u8;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_match_the_cpp_types() {
        assert_eq!(std::mem::size_of::<WebUChar32>(), 4);
        assert_eq!(std::mem::size_of::<WebUChar>(), 2);
        assert_eq!(std::mem::size_of::<WebLChar>(), 1);
    }
}
