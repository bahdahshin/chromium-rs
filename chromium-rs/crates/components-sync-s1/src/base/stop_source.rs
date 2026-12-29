// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/base/stop_source.h`.

/// Where a stop of sync came from. Values 0, 4 and 5 are deprecated and are not
/// used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum StopSource {
    /// The user signed out of Chrome.
    SignOut = 1,
    /// A dashboard stop-and-clear on the server.
    BirthdayError = 2,
    /// The on/off switch in settings for mobile Chrome.
    ChromeSyncSettings = 3,
}

/// `STOP_SOURCE_LIMIT`: one more than the largest value, for histograms.
pub const STOP_SOURCE_LIMIT: i32 = 6;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_cpp_enum() {
        assert_eq!(1, StopSource::SignOut as i32);
        assert_eq!(2, StopSource::BirthdayError as i32);
        assert_eq!(3, StopSource::ChromeSyncSettings as i32);
        assert!((StopSource::ChromeSyncSettings as i32) < STOP_SOURCE_LIMIT);
    }
}
