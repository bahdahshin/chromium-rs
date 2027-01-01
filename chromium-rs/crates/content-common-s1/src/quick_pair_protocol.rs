// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/quick_pair/common/protocol.h` and `.cc`.

use std::fmt;

/// `ash::quick_pair::Protocol`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    /// Google Fast Pair.
    FastPairInitial = 0,
    FastPairRetroactive = 1,
    FastPairSubsequent = 2,
}

/// `operator<<(std::ostream&, Protocol)`.
impl fmt::Display for Protocol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Protocol::FastPairInitial => "[Fast Pair Initial]",
            Protocol::FastPairRetroactive => "[Fast Pair Retroactive]",
            Protocol::FastPairSubsequent => "[Fast Pair Subsequent]",
        };
        f.write_str(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_each_protocol() {
        assert_eq!(Protocol::FastPairInitial.to_string(), "[Fast Pair Initial]");
        assert_eq!(
            Protocol::FastPairRetroactive.to_string(),
            "[Fast Pair Retroactive]"
        );
        assert_eq!(
            Protocol::FastPairSubsequent.to_string(),
            "[Fast Pair Subsequent]"
        );
    }
}
