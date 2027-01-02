// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `extensions/browser/api/declarative_webrequest/request_stage.{h,cc}`.

/// The stages of the web request during which a condition could be tested and
/// an action could be applied. Each stage is one bit.
///
/// Not all stages are supported in declarative Web Request, only those in
/// [`ACTIVE_STAGES`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum RequestStage {
    OnBeforeRequest = 1 << 0,
    OnBeforeSendHeaders = 1 << 1,
    OnSendHeaders = 1 << 2,
    OnHeadersReceived = 1 << 3,
    OnAuthRequired = 1 << 4,
    OnBeforeRedirect = 1 << 5,
    OnResponseStarted = 1 << 6,
    OnCompleted = 1 << 7,
    OnError = 1 << 8,
}

/// The bitmap with active stages.
pub const ACTIVE_STAGES: u32 = RequestStage::OnBeforeRequest as u32
    | RequestStage::OnBeforeSendHeaders as u32
    | RequestStage::OnHeadersReceived as u32
    | RequestStage::OnAuthRequired as u32;

/// The highest bit in [`ACTIVE_STAGES`]. It allows iterating over all active
/// stages in a loop. `HighestBit<n>` in the C++ is the largest power of two
/// that is at most `n`.
pub const LAST_ACTIVE_STAGE: u32 = highest_bit(ACTIVE_STAGES);

const fn highest_bit(n: u32) -> u32 {
    // `n` is never zero for the active stages; for zero this gives zero.
    if n == 0 {
        0
    } else {
        1 << (u32::BITS - 1 - n.leading_zeros())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_stages_are_the_four_supported_ones() {
        assert_eq!(27, ACTIVE_STAGES);
        assert_eq!(1 | 2 | 8 | 16, ACTIVE_STAGES);
    }

    #[test]
    fn last_active_stage_is_the_highest_active_bit() {
        assert_eq!(16, LAST_ACTIVE_STAGE);
        assert_eq!(RequestStage::OnAuthRequired as u32, LAST_ACTIVE_STAGE);
    }

    #[test]
    fn highest_bit_of_small_numbers() {
        assert_eq!(1, highest_bit(1));
        assert_eq!(2, highest_bit(3));
        assert_eq!(4, highest_bit(6));
        assert_eq!(8, highest_bit(13));
        assert_eq!(16, highest_bit(27));
    }
}
