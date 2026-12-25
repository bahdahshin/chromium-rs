// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_version.h`: an HTTP (major, minor) version pair.

/// A (major, minor) HTTP version, packed into one `u32` as in C++: the major
/// number in the high 16 bits and the minor number in the low 16 bits. The
/// derived ordering compares major first, then minor, as the C++ defaulted
/// `operator<=>` does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HttpVersion {
    // Packed as <major>:<minor>.
    value: u32,
}

impl HttpVersion {
    /// Builds a version from its major and minor numbers.
    pub const fn new(major: u16, minor: u16) -> Self {
        HttpVersion {
            value: ((major as u32) << 16) | minor as u32,
        }
    }

    /// The major version number.
    pub const fn major_value(&self) -> u16 {
        (self.value >> 16) as u16
    }

    /// The minor version number.
    pub const fn minor_value(&self) -> u16 {
        (self.value & 0xffff) as u16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_zero_zero() {
        let version = HttpVersion::default();
        assert_eq!(version.major_value(), 0);
        assert_eq!(version.minor_value(), 0);
        assert_eq!(version, HttpVersion::new(0, 0));
    }

    #[test]
    fn accessors() {
        let version = HttpVersion::new(1, 1);
        assert_eq!(version.major_value(), 1);
        assert_eq!(version.minor_value(), 1);
        let version = HttpVersion::new(65535, 65535);
        assert_eq!(version.major_value(), 65535);
        assert_eq!(version.minor_value(), 65535);
    }

    #[test]
    fn ordering_is_major_then_minor() {
        assert!(HttpVersion::new(1, 0) < HttpVersion::new(1, 1));
        assert!(HttpVersion::new(1, 65535) < HttpVersion::new(2, 0));
        assert!(HttpVersion::new(2, 0) > HttpVersion::new(1, 1));
        assert_eq!(HttpVersion::new(2, 0), HttpVersion::new(2, 0));
    }
}
