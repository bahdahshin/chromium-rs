// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/startup_visibility.h`.

/// `metrics::StartupVisibility`. The numbers are recorded in histograms.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StartupVisibility {
    Unknown = 0,
    Background = 1,
    Foreground = 2,
}

impl StartupVisibility {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Foreground;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_value_is_the_last_value() {
        assert_eq!(StartupVisibility::MAX_VALUE, StartupVisibility::Foreground);
        assert_eq!(StartupVisibility::MAX_VALUE as i32, 2);
    }
}
