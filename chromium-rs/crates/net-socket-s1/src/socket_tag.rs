// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/socket_tag.h` and `net/socket/socket_tag.cc`, for Linux
//! and ChromeOS.
//!
//! Only Android has a UID and a TrafficStats tag. On the other systems every
//! tag is the same, so all tags compare equal, and none is less than another.
//! `SocketTag::Apply` is not ported: the C++ reaches `NOTREACHED()` for it on
//! these systems.

use std::cmp::Ordering;
use std::fmt;

/// A tag for traffic accounting on a socket. Linux and ChromeOS have no
/// fields.
#[derive(Clone, Copy, Debug, Default)]
pub struct SocketTag;

impl PartialEq for SocketTag {
    /// All tags are equal on Linux and ChromeOS.
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for SocketTag {}

impl PartialOrd for SocketTag {
    /// No tag is less than another, so this is always `Equal`, as the C++
    /// `operator<` returns `false`.
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SocketTag {
    fn cmp(&self, _other: &Self) -> Ordering {
        Ordering::Equal
    }
}

impl fmt::Display for SocketTag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SocketTag()")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_tags_are_equal() {
        let a = SocketTag;
        let b = SocketTag;
        assert!(a == b);
        assert!(a.partial_cmp(&b) == Some(Ordering::Equal));
        assert_eq!(a.to_string(), "SocketTag()");
    }
}
