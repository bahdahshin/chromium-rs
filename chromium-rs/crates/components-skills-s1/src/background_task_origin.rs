// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/unexportable_keys/background_task_origin.h` and `.cc`.

/// `unexportable_keys::BackgroundTaskOrigin`: who started a background task.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BackgroundTaskOrigin {
    RefreshTokenBinding = 0,
    DeviceBoundSessionCredentials = 1,
    DeviceBoundSessionCredentialsPrototype = 2,
    OrphanedKeyGarbageCollection = 3,
    ColocationProof = 4,
}

/// `GetBackgroundTaskOriginSuffixForHistograms`: the suffix that is added to
/// the histogram names of a task of this origin.
pub fn get_background_task_origin_suffix_for_histograms(
    origin: BackgroundTaskOrigin,
) -> &'static str {
    match origin {
        BackgroundTaskOrigin::RefreshTokenBinding => ".RefreshTokenBinding",
        BackgroundTaskOrigin::DeviceBoundSessionCredentials => ".DeviceBoundSessions",
        BackgroundTaskOrigin::DeviceBoundSessionCredentialsPrototype => ".BoundSessionCredentials",
        BackgroundTaskOrigin::OrphanedKeyGarbageCollection => ".OrphanedKeyGarbageCollection",
        BackgroundTaskOrigin::ColocationProof => ".ColocationProof",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suffixes() {
        assert_eq!(
            ".RefreshTokenBinding",
            get_background_task_origin_suffix_for_histograms(
                BackgroundTaskOrigin::RefreshTokenBinding
            )
        );
        assert_eq!(
            ".DeviceBoundSessions",
            get_background_task_origin_suffix_for_histograms(
                BackgroundTaskOrigin::DeviceBoundSessionCredentials
            )
        );
        assert_eq!(
            ".BoundSessionCredentials",
            get_background_task_origin_suffix_for_histograms(
                BackgroundTaskOrigin::DeviceBoundSessionCredentialsPrototype
            )
        );
        assert_eq!(
            ".OrphanedKeyGarbageCollection",
            get_background_task_origin_suffix_for_histograms(
                BackgroundTaskOrigin::OrphanedKeyGarbageCollection
            )
        );
        assert_eq!(
            ".ColocationProof",
            get_background_task_origin_suffix_for_histograms(BackgroundTaskOrigin::ColocationProof)
        );
    }

    #[test]
    fn values() {
        assert_eq!(0, BackgroundTaskOrigin::RefreshTokenBinding as i32);
        assert_eq!(4, BackgroundTaskOrigin::ColocationProof as i32);
    }
}
