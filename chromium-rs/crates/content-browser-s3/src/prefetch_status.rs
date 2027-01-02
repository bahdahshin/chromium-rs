// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/preloading/prefetch/prefetch_status.h`: the status
//! of a prefetch, and its conversion to a preloading failure reason.
//!
//! The numbers are the values of the C++ enum, which are written to logs, so
//! they are kept as they are. Entries are not renumbered.

use content_public_s1::preloading::PreloadingFailureReason;

/// `content::PrefetchStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PrefetchStatus {
    PrefetchNotUsedProbeFailed = 2,
    PrefetchNotStarted = 3,
    PrefetchIneligibleUserHasCookies = 5,
    PrefetchIneligibleUserHasServiceWorker = 6,
    PrefetchIneligibleSchemeIsNotHttps = 7,
    PrefetchIneligibleNonDefaultStoragePartition = 9,
    PrefetchNotFinishedInTime = 10,
    PrefetchFailedNetError = 11,
    PrefetchFailedNon2XX = 12,
    PrefetchFailedMIMENotSupported = 13,
    PrefetchSuccessful = 14,
    PrefetchIneligibleRetryAfter = 27,
    PrefetchIneligiblePrefetchProxyNotAvailable = 28,
    PrefetchIsPrivacyDecoy = 29,
    PrefetchIsStale = 30,
    PrefetchNotUsedCookiesChanged = 34,
    PrefetchIneligibleHostIsNonUnique = 36,
    PrefetchIneligibleDataSaverEnabled = 37,
    PrefetchIneligibleExistingProxy = 38,
    PrefetchHeldback = 40,
    PrefetchResponseUsed = 42,
    PrefetchFailedInvalidRedirect = 43,
    PrefetchFailedIneligibleRedirect = 44,
    PrefetchIneligibleSameSiteCrossOriginPrefetchRequiredProxy = 46,
    PrefetchIneligibleBatterySaverEnabled = 47,
    PrefetchIneligiblePreloadingDisabled = 48,
    PrefetchEvictedAfterCandidateRemoved = 50,
    PrefetchEvictedForNewerPrefetch = 51,
    PrefetchIneligibleRedirectFromServiceWorker = 52,
    PrefetchIneligibleRedirectToServiceWorker = 53,
    PrefetchIneligibleUserHasServiceWorkerNoFetchHandler = 54,
    PrefetchEvictedAfterBrowsingDataRemoved = 55,
    PrefetchCancelledOnUserNavigation = 56,
    PrefetchIneligibleBlockedByConnectionAllowlist = 57,
    PrefetchIneligibleCrossOrigin = 58,
}

/// `PrefetchStatus::kMaxValue`, which is `kPrefetchIneligibleCrossOrigin`.
pub const PREFETCH_STATUS_MAX_VALUE: PrefetchStatus = PrefetchStatus::PrefetchIneligibleCrossOrigin;

// static_assert: the largest status, plus the common end of the reasons, still
// fits below the end of the reasons that `content` reserves.
const _: () = assert!(
    PREFETCH_STATUS_MAX_VALUE as i32
        + PreloadingFailureReason::PreloadingFailureReasonCommonEnd as i32
        <= PreloadingFailureReason::PreloadingFailureReasonContentEnd as i32
);

/// `ToPreloadingFailureReason`: the status plus
/// `PreloadingFailureReasonCommonEnd`. The C++ enum takes any integer, while
/// [`PreloadingFailureReason`] lists only its named values, so the number is
/// returned as it is.
pub fn to_preloading_failure_reason(prefetch_container_metrics: PrefetchStatus) -> i32 {
    prefetch_container_metrics as i32
        + PreloadingFailureReason::PreloadingFailureReasonCommonEnd as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_keep_the_cpp_numbers() {
        assert_eq!(PrefetchStatus::PrefetchNotUsedProbeFailed as i32, 2);
        assert_eq!(PrefetchStatus::PrefetchSuccessful as i32, 14);
        assert_eq!(PrefetchStatus::PrefetchResponseUsed as i32, 42);
        assert_eq!(PREFETCH_STATUS_MAX_VALUE as i32, 58);
    }

    #[test]
    fn failure_reason_adds_the_common_end() {
        assert_eq!(
            to_preloading_failure_reason(PrefetchStatus::PrefetchSuccessful),
            114
        );
        assert_eq!(to_preloading_failure_reason(PREFETCH_STATUS_MAX_VALUE), 158);
        assert_eq!(
            to_preloading_failure_reason(PrefetchStatus::PrefetchNotStarted),
            103
        );
    }
}
