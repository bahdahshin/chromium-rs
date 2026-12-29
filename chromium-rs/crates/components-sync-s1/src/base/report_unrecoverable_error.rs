// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/base/report_unrecoverable_error.h` and `.cc`.

use chromium_base::token::Random;

/// `version_info::Channel`, for the channels that this file compares. No crate
/// of the tree ports `version_info`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Unknown,
    Default,
    Canary,
    Dev,
    Beta,
    Stable,
}

/// The fraction of errors that is uploaded. It is 0.0: crash reporting is off,
/// and should only be turned on for a specific datatype error.
const ERROR_UPLOAD_RATIO: f64 = 0.0;

/// `ReportUnrecoverableError`. Only canary and dev builds upload. `random` is
/// the random source of `base::RandDouble()`, and `dump_without_crashing` is
/// `base::debug::DumpWithoutCrashing()`, which the caller supplies.
pub fn report_unrecoverable_error(
    channel: Channel,
    random: &dyn Random,
    dump_without_crashing: impl FnOnce(),
) {
    // Only upload on canary and dev builds, to avoid overwhelming the crash
    // server.
    if channel != Channel::Canary && channel != Channel::Dev {
        return;
    }
    // We are not allowed to upload errors at this ratio.
    if ERROR_UPLOAD_RATIO <= 0.0 {
        return;
    }
    if random.double() > ERROR_UPLOAD_RATIO {
        return;
    }
    dump_without_crashing();
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use chromium_base::token::TestRandom;

    use super::*;

    #[test]
    fn never_dumps_because_the_upload_ratio_is_zero() {
        let random = TestRandom::default();
        for channel in [Channel::Canary, Channel::Dev, Channel::Stable] {
            let dumped = Cell::new(false);
            report_unrecoverable_error(channel, &random, || dumped.set(true));
            assert!(!dumped.get());
        }
    }
}
