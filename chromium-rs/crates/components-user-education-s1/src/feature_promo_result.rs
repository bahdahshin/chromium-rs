// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/user_education/common/feature_promo/feature_promo_result.{h,cc}`.

use std::fmt;

/// `FeaturePromoResult::Failure`. The discriminants are persisted to logs, so
/// they must not be renumbered or reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Failure {
    /// The promo was canceled before it could show.
    Canceled = 0,
    /// A step unexpectedly failed while showing the promo.
    Error = 1,
    /// The promo could not be shown due to a conflict with other UI not
    /// specified by a more specific result.
    BlockedByUi = 2,
    /// The promo could not be shown due to a conflict with another promotion.
    BlockedByPromo = 3,
    /// The promo failed to meet the requirements set out in the Feature
    /// Engagement configuration.
    BlockedByConfig = 4,
    /// The promo is currently snoozed.
    Snoozed = 5,
    /// Promos are prohibited in this context (for example in an "off the
    /// record" or guest app, or a closing window), but may be allowed in other
    /// contexts.
    BlockedByContext = 6,
    /// The `base::Feature` for the IPH is not enabled.
    FeatureDisabled = 7,
    /// The promo is of a type that can be permanently dismissed, and it has
    /// been (for per-app promos, only for the current app).
    PermanentlyDismissed = 8,
    /// The promo is inside the session startup grace period.
    BlockedByGracePeriod = 9,
    /// It has not been long enough since the last heavyweight promo.
    BlockedByCooldown = 10,
    /// The promo recently aborted due to a UI change and cannot be shown
    /// again for a short period of time.
    RecentlyAborted = 11,
    /// The promo has been shown so many times that it should be considered
    /// permanently dismissed.
    ExceededMaxShowCount = 12,
    /// The user is still inside the new profile grace period.
    BlockedByNewProfile = 13,
    /// The promo may reshow after dismissal, but the required time has not
    /// elapsed yet.
    BlockedByReshowDelay = 14,
    /// The promo sat in the queue for too long and expired. This is a
    /// diagnosis by exclusion. (User Education 2.5 only.)
    TimedOut = 15,
    /// It is not valid to re-queue an already-queued promo.
    AlreadyQueued = 16,
    /// The anchor is not currently visible.
    AnchorNotVisible = 17,
    /// The target surface is not active.
    AnchorSurfaceNotActive = 18,
    /// The target window is too small, or collapsed in a way that makes
    /// success unlikely.
    WindowTooSmall = 19,
    /// The promo takes focus and the user is doing something that would be
    /// interrupted (such as typing).
    BlockedByUserActivity = 20,
}

impl Failure {
    /// `Failure::kMaxValue`.
    pub const MAX_VALUE: Failure = Failure::BlockedByUserActivity;
}

impl fmt::Display for Failure {
    /// `operator<<(std::ostream&, Failure)`: writes `FeaturePromoResult::k` and
    /// the failure name.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "FeaturePromoResult::k{}",
            FeaturePromoResult::get_failure_name(*self)
        )
    }
}

/// Either `Success` or one of the [`Failure`] reasons. It is truthy when it is
/// a success, and it can be compared with a `Failure` directly.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FeaturePromoResult {
    failure: Option<Failure>,
}

impl FeaturePromoResult {
    /// `FeaturePromoResult::Success()`.
    pub fn success() -> Self {
        Self::default()
    }

    /// `FeaturePromoResult::GetFailureName`: the name for `failure` when
    /// outputting histograms, also used for pretty-printing.
    pub fn get_failure_name(failure: Failure) -> &'static str {
        match failure {
            Failure::Canceled => "Canceled",
            Failure::Error => "Error",
            Failure::BlockedByUi => "BlockedByUi",
            Failure::BlockedByPromo => "BlockedByPromo",
            Failure::BlockedByConfig => "BlockedByConfig",
            Failure::Snoozed => "Snoozed",
            Failure::BlockedByContext => "BlockedByContext",
            Failure::FeatureDisabled => "FeatureDisabled",
            Failure::PermanentlyDismissed => "PermanentlyDismissed",
            Failure::BlockedByGracePeriod => "BlockedByGracePeriod",
            Failure::BlockedByCooldown => "BlockedByCooldown",
            Failure::RecentlyAborted => "RecentlyAborted",
            Failure::ExceededMaxShowCount => "ExceededMaxShowCount",
            Failure::BlockedByNewProfile => "BlockedByNewProfile",
            Failure::BlockedByReshowDelay => "BlockedByReshowDelay",
            Failure::TimedOut => "TimedOut",
            Failure::AlreadyQueued => "AlreadyQueued",
            Failure::AnchorNotVisible => "AnchorNotVisible",
            Failure::AnchorSurfaceNotActive => "AnchorSurfaceNotActive",
            Failure::WindowTooSmall => "WindowTooSmall",
            Failure::BlockedByUserActivity => "BlockedByUserActivity",
        }
    }

    /// Returns true if the promo can never show again.
    pub fn is_permanently_blocked(&self) -> bool {
        matches!(
            self.failure,
            Some(Failure::PermanentlyDismissed | Failure::ExceededMaxShowCount)
        )
    }

    /// Returns true if the promo is unlikely to show in this browser instance.
    pub fn is_blocked_this_instance(&self) -> bool {
        self.is_permanently_blocked()
            || matches!(
                self.failure,
                Some(Failure::FeatureDisabled | Failure::BlockedByContext)
            )
    }

    /// `operator bool`: true when this is a success.
    pub fn is_success(&self) -> bool {
        self.failure.is_none()
    }

    /// `operator!`: true when this is a failure.
    pub fn is_failure(&self) -> bool {
        self.failure.is_some()
    }

    /// The failure reason, or `None` for a success.
    pub fn failure(&self) -> Option<Failure> {
        self.failure
    }
}

impl From<Failure> for FeaturePromoResult {
    /// `FeaturePromoResult(Failure reason)` and `operator=(Failure)`.
    fn from(reason: Failure) -> Self {
        Self {
            failure: Some(reason),
        }
    }
}

impl PartialEq<Failure> for FeaturePromoResult {
    /// `FeaturePromoResult::operator==(Failure)`: a failure equal to `other`.
    fn eq(&self, other: &Failure) -> bool {
        self.failure == Some(*other)
    }
}

impl PartialEq<FeaturePromoResult> for Failure {
    /// `operator==(Failure, const FeaturePromoResult&)`: only a failure result
    /// can be equal to a failure.
    fn eq(&self, other: &FeaturePromoResult) -> bool {
        other.failure == Some(*self)
    }

    /// `operator!=(Failure, const FeaturePromoResult&)`. Unlike the negation of
    /// `==`, this is false for a success: it is `!other && f != other.failure()`.
    #[allow(clippy::partialeq_ne_impl)]
    fn ne(&self, other: &FeaturePromoResult) -> bool {
        other.failure.is_some() && other.failure != Some(*self)
    }
}

impl fmt::Display for FeaturePromoResult {
    /// `operator<<(std::ostream&, const FeaturePromoResult&)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.failure {
            Some(failure) => write!(f, "{failure}"),
            None => write!(f, "FeaturePromoResult::Success()"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn success_is_truthy_and_not_a_failure() {
        let result = FeaturePromoResult::success();
        assert!(result.is_success());
        assert!(!result.is_failure());
        assert_eq!(result.failure(), None);
        assert_eq!(result.to_string(), "FeaturePromoResult::Success()");
    }

    #[test]
    fn failure_compares_with_failure_reason() {
        let result = FeaturePromoResult::from(Failure::Snoozed);
        assert!(!result.is_success());
        assert!(result.is_failure());
        assert!(result == Failure::Snoozed);
        assert!(result != Failure::Canceled);
        assert_eq!(result.failure(), Some(Failure::Snoozed));
        assert_eq!(result.to_string(), "FeaturePromoResult::kSnoozed");
    }

    #[test]
    fn reverse_comparison_is_false_for_success() {
        let success = FeaturePromoResult::success();
        assert!(!(Failure::Canceled == success));
        assert!(!(Failure::Canceled != success));
        let failure = FeaturePromoResult::from(Failure::Canceled);
        assert!(Failure::Canceled == failure);
        assert!(!(Failure::Canceled != failure));
        assert!(Failure::Snoozed != failure);
    }

    #[test]
    fn permanently_blocked_reasons() {
        assert!(FeaturePromoResult::from(Failure::PermanentlyDismissed).is_permanently_blocked());
        assert!(FeaturePromoResult::from(Failure::ExceededMaxShowCount).is_permanently_blocked());
        assert!(!FeaturePromoResult::from(Failure::Snoozed).is_permanently_blocked());
    }

    #[test]
    fn blocked_this_instance_reasons() {
        assert!(FeaturePromoResult::from(Failure::FeatureDisabled).is_blocked_this_instance());
        assert!(FeaturePromoResult::from(Failure::BlockedByContext).is_blocked_this_instance());
        assert!(FeaturePromoResult::from(Failure::PermanentlyDismissed).is_blocked_this_instance());
        assert!(!FeaturePromoResult::from(Failure::BlockedByCooldown).is_blocked_this_instance());
        assert!(!FeaturePromoResult::success().is_blocked_this_instance());
    }

    #[test]
    fn failure_names_and_discriminants() {
        assert_eq!(Failure::Canceled as u8, 0);
        assert_eq!(Failure::BlockedByUserActivity as u8, 20);
        assert_eq!(Failure::MAX_VALUE, Failure::BlockedByUserActivity);
        assert_eq!(
            FeaturePromoResult::get_failure_name(Failure::AnchorSurfaceNotActive),
            "AnchorSurfaceNotActive"
        );
        assert_eq!(
            Failure::WindowTooSmall.to_string(),
            "FeaturePromoResult::kWindowTooSmall"
        );
    }
}
