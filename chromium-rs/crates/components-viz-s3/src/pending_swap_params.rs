// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/viz/service/display/pending_swap_params.{h,cc}`.

/// `viz::PendingSwapParams`: how many swaps may be pending, with optional
/// limits for the refresh rates 72, 90 and 120 Hz.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PendingSwapParams {
    pub max_pending_swaps: i32,
    /// The max number of pending frames at 72 Hz. Falls back to
    /// `max_pending_swaps` when not set.
    pub max_pending_swaps_72hz: Option<i32>,
    /// The max number of pending frames at 90 Hz. Falls back to
    /// `max_pending_swaps` when not set.
    pub max_pending_swaps_90hz: Option<i32>,
    /// The max number of pending frames at or above 120 Hz. Falls back to
    /// `max_pending_swaps` when not set.
    pub max_pending_swaps_120hz: Option<i32>,
}

impl PendingSwapParams {
    pub const fn new(max_pending_swaps: i32) -> Self {
        Self {
            max_pending_swaps,
            max_pending_swaps_72hz: None,
            max_pending_swaps_90hz: None,
            max_pending_swaps_120hz: None,
        }
    }

    /// `GetMax`: the largest of the set limits and `max_pending_swaps`.
    pub fn get_max(&self) -> i32 {
        [
            Some(self.max_pending_swaps),
            self.max_pending_swaps_72hz,
            self.max_pending_swaps_90hz,
            self.max_pending_swaps_120hz,
        ]
        .into_iter()
        .flatten()
        .fold(self.max_pending_swaps, i32::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_max_without_limits_is_the_base_value() {
        assert_eq!(PendingSwapParams::new(3).get_max(), 3);
    }

    #[test]
    fn get_max_takes_the_largest_set_limit() {
        let mut params = PendingSwapParams::new(2);
        params.max_pending_swaps_72hz = Some(4);
        params.max_pending_swaps_90hz = Some(1);
        assert_eq!(params.get_max(), 4);
        params.max_pending_swaps_120hz = Some(6);
        assert_eq!(params.get_max(), 6);
    }

    #[test]
    fn get_max_never_goes_below_the_base_value() {
        let mut params = PendingSwapParams::new(5);
        params.max_pending_swaps_90hz = Some(1);
        assert_eq!(params.get_max(), 5);
    }
}
