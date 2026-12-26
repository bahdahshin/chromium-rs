// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/content_settings/core/common/content_settings_metadata.{h,cc}`.

use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_mojom::components::content_settings::core::common::content_settings_enums::{
    SessionModel, TpcdMetadataCohort, TpcdMetadataRuleSource,
};
use components_history_s1::content_settings_constraints::ContentSettingConstraints;

/// `content_settings::RuleMetaData`: the metadata of a content setting rule.
///
/// Copies are made with `clone`, which is the C++ `Clone()`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RuleMetaData {
    // Last Modified data as specified by some UserModifiableProvider
    // implementations. May be zero.
    last_modified: Time,
    // Date when a permission-gate feature was used the last time. Verifying
    // and/or changing the value of the content setting is not considered as
    // `used`.
    last_used: Time,
    // Last visited data as specified by some UserModifiableProvider
    // implementations. Only non-zero when the constraint
    // `track_last_visit_for_autoexpiration` is enabled.
    last_visited: Time,
    // Expiration date if defined through a ContentSettingsConstraint. May be
    // zero.
    expiration: Time,
    // SessionModel as defined through a ContentSettingsConstraint.
    session_model: SessionModel,
    // The lifetime of the setting. This may be zero if and only if `expiration`
    // is zero.
    lifetime: TimeDelta,
    // TPCD Metadata Source (go/measure3pcddtdeployment).
    tpcd_metadata_rule_source: TpcdMetadataRuleSource,
    tpcd_metadata_cohort: TpcdMetadataCohort,
    tpcd_metadata_elected_dtrp: u32,
    // Set to true if the user has explicitly "undone" the autorevocation using the
    // Safety Hub UI.
    autorevocation_bypassed_by_user: bool,
}

impl RuleMetaData {
    pub fn last_modified(&self) -> Time {
        self.last_modified
    }

    pub fn set_last_modified(&mut self, last_modified: Time) {
        self.last_modified = last_modified;
    }

    pub fn last_used(&self) -> Time {
        self.last_used
    }

    pub fn set_last_used(&mut self, last_used: Time) {
        self.last_used = last_used;
    }

    pub fn last_visited(&self) -> Time {
        self.last_visited
    }

    pub fn set_last_visited(&mut self, visited: Time) {
        self.last_visited = visited;
    }

    pub fn expiration(&self) -> Time {
        self.expiration
    }

    pub fn session_model(&self) -> SessionModel {
        self.session_model
    }

    pub fn set_session_model(&mut self, session_model: SessionModel) {
        self.session_model = session_model;
    }

    pub fn tpcd_metadata_rule_source(&self) -> TpcdMetadataRuleSource {
        self.tpcd_metadata_rule_source
    }

    pub fn set_tpcd_metadata_rule_source(&mut self, rule_source: TpcdMetadataRuleSource) {
        self.tpcd_metadata_rule_source = rule_source;
    }

    pub fn tpcd_metadata_cohort(&self) -> TpcdMetadataCohort {
        self.tpcd_metadata_cohort
    }

    pub fn set_tpcd_metadata_cohort(&mut self, cohort: TpcdMetadataCohort) {
        self.tpcd_metadata_cohort = cohort;
    }

    pub fn tpcd_metadata_elected_dtrp(&self) -> u32 {
        self.tpcd_metadata_elected_dtrp
    }

    pub fn set_tpcd_metadata_elected_dtrp(&mut self, elected_dtrp: u32) {
        self.tpcd_metadata_elected_dtrp = elected_dtrp;
    }

    pub fn lifetime(&self) -> TimeDelta {
        self.lifetime
    }

    /// Sets the member variables from `constraints`.
    pub fn set_from_constraints(&mut self, constraints: &ContentSettingConstraints) {
        self.session_model = constraints.session_model();
        self.set_expiration_and_lifetime(constraints.expiration(), constraints.lifetime());
    }

    /// Sets the expiration and the lifetime. The expiration may be zero if and only
    /// if the lifetime is zero. Otherwise both must be non-zero. The lifetime must
    /// be non-negative.
    ///
    /// # Panics
    ///
    /// Panics if the expiration is zero but the lifetime is not, or the other way
    /// round, or if the lifetime is negative. These are the C++ `CHECK`s.
    pub fn set_expiration_and_lifetime(&mut self, expiration: Time, lifetime: TimeDelta) {
        assert_eq!(lifetime == TimeDelta::ZERO, expiration.is_null());
        assert!(lifetime >= TimeDelta::ZERO);
        self.expiration = expiration;
        self.lifetime = lifetime;
    }

    /// Returns whether the rule is expired. The expiration is handled by the
    /// host content settings map, so clients do not have to check it.
    pub fn is_expired(&self, clock: &dyn Clock) -> bool {
        !self.expiration().is_null() && self.expiration() <= clock.now()
    }

    /// Computes the lifetime of a setting, from the lifetime and expiration that
    /// were read from persistent storage. The current time is the system clock.
    pub fn compute_lifetime(lifetime: TimeDelta, expiration: Time) -> TimeDelta {
        Self::compute_lifetime_at(lifetime, expiration, time_now())
    }

    /// `compute_lifetime`, with the current time `now` given by the caller, as
    /// `base::Time::Now()` would return it.
    pub fn compute_lifetime_at(lifetime: TimeDelta, expiration: Time, now: Time) -> TimeDelta {
        if lifetime != TimeDelta::ZERO && expiration.is_null() {
            // This is an invalid state, since:
            // * old writes would have written a nonzero expiration and zero lifetime,
            //   or zero expiration and zero lifetime;
            // * new writes would write a nonzero expiration and nonzero lifetime, or
            //   zero expiration and zero lifetime.
            //
            // Yet when we read from disk, we got a zero expiration and nonzero
            // lifetime. This indicates disk corruption: the expiration field is
            // either missing or mangled. We therefore defer to the expiration, and
            // give up on the lifetime. This has the effect that temporary settings
            // may become permanent in the event of disk corruption; but this has
            // always been the case.
            return TimeDelta::ZERO;
        }

        if expiration.is_null() {
            return TimeDelta::ZERO;
        }
        if lifetime != TimeDelta::ZERO {
            return lifetime;
        }

        let lifetime = expiration - now;
        if lifetime < TimeDelta::ZERO {
            // Not setting to zero, since a non-null expiration does not make sense
            // with a zero lifetime.
            return TimeDelta::from_micros(1);
        }
        lifetime
    }

    pub fn autorevocation_bypassed_by_user(&self) -> bool {
        self.autorevocation_bypassed_by_user
    }

    pub fn set_autorevocation_bypassed_by_user(&mut self, bypassed: bool) {
        self.autorevocation_bypassed_by_user = bypassed;
    }
}

/// `base::Time::Now()`, in the epoch of `chromium_base::time::Time`.
fn time_now() -> Time {
    let micros = match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(since_epoch) => i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX),
        Err(before_epoch) => {
            -i64::try_from(before_epoch.duration().as_micros()).unwrap_or(i64::MAX)
        }
    };
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    fn at_secs(secs: i64) -> Time {
        Time::UNIX_EPOCH + TimeDelta::from_secs(secs)
    }

    /// A clock that reads the given time, as `ScopedTimeClockOverrides` does.
    fn clock_at_secs(secs: i64) -> TestClock {
        let clock = TestClock::default();
        clock.set_now(at_secs(secs));
        clock
    }

    #[test]
    fn compute_metadata() {
        {
            let now = at_secs(12345);
            // When no lifetime and expiration are provided, the result should also be
            // "empty".
            assert_eq!(
                TimeDelta::ZERO,
                RuleMetaData::compute_lifetime_at(TimeDelta::ZERO, Time::default(), now)
            );

            // The lifetime is computed conservatively when no explicit lifetime is
            // provided.
            assert_eq!(
                TimeDelta::from_secs(11111),
                RuleMetaData::compute_lifetime_at(TimeDelta::ZERO, at_secs(23456), now)
            );

            // The lifetime is returned directly, if provided.
            assert_eq!(
                TimeDelta::from_secs(10),
                RuleMetaData::compute_lifetime_at(TimeDelta::from_secs(10), at_secs(23456), now)
            );
        }

        {
            let now = at_secs(23456);
            // If the expiration is in the past, the computed lifetime is non-zero but
            // short.
            assert_eq!(
                TimeDelta::from_micros(1),
                RuleMetaData::compute_lifetime_at(TimeDelta::ZERO, at_secs(12345), now)
            );
        }
    }

    #[test]
    fn compute_metadata_invalid() {
        // Supplying a lifetime but no expiration defers to the expiration.
        assert_eq!(
            TimeDelta::from_secs(0),
            RuleMetaData::compute_lifetime_at(
                TimeDelta::from_secs(10),
                Time::default(),
                at_secs(12345)
            )
        );
    }

    #[test]
    fn compute_metadata_with_clock_and_system_time() {
        // `compute_lifetime` reads the system clock: the result is the expiration
        // minus that time, or one microsecond when the expiration is in the past.
        assert_eq!(
            TimeDelta::from_micros(1),
            RuleMetaData::compute_lifetime(TimeDelta::ZERO, at_secs(1))
        );
        // `is_expired` reads the clock it is given.
        let mut metadata = RuleMetaData::default();
        metadata.set_expiration_and_lifetime(at_secs(12345), TimeDelta::from_secs(1));
        assert!(metadata.is_expired(&clock_at_secs(12345)));
        assert!(!metadata.is_expired(&clock_at_secs(12344)));
    }

    #[test]
    fn default_constructor() {
        let metadata = RuleMetaData::default();
        assert_eq!(metadata.last_modified(), Time::default());
        assert_eq!(metadata.last_used(), Time::default());
        assert_eq!(metadata.last_visited(), Time::default());
        assert_eq!(metadata.expiration(), Time::default());
        assert_eq!(metadata.session_model(), SessionModel::DURABLE);
        assert_eq!(metadata.lifetime(), TimeDelta::ZERO);
        assert!(!metadata.autorevocation_bypassed_by_user());
    }

    #[test]
    fn set_from_constraints() {
        let mut constraints = ContentSettingConstraints::new(at_secs(12345));
        constraints.set_session_model(SessionModel::USER_SESSION);
        constraints.set_lifetime(TimeDelta::from_days(10));

        let mut metadata = RuleMetaData::default();
        metadata.set_from_constraints(&constraints);

        assert_eq!(metadata.session_model(), SessionModel::USER_SESSION);
        assert_eq!(
            metadata.expiration(),
            at_secs(12345) + TimeDelta::from_days(10)
        );
        assert_eq!(metadata.lifetime(), TimeDelta::from_days(10));
    }

    #[test]
    fn set_expiration_and_lifetime() {
        let now = time_now();
        let mut metadata = RuleMetaData::default();
        metadata
            .set_expiration_and_lifetime(now + TimeDelta::from_days(1), TimeDelta::from_days(2));
        assert_eq!(metadata.expiration(), now + TimeDelta::from_days(1));
        assert_eq!(metadata.lifetime(), TimeDelta::from_days(2));
    }

    #[test]
    fn comparison() {
        let mut m1 = RuleMetaData::default();
        let m2 = RuleMetaData::default();
        assert_eq!(m1, m2);

        let modifiers: [fn(&mut RuleMetaData); 9] = [
            |m| m.set_last_modified(at_secs(123)),
            |m| m.set_last_used(at_secs(234)),
            |m| m.set_last_visited(at_secs(345)),
            |m| m.set_expiration_and_lifetime(at_secs(345), TimeDelta::from_days(2)),
            |m| m.set_session_model(SessionModel::USER_SESSION),
            |m| m.set_tpcd_metadata_rule_source(TpcdMetadataRuleSource::SOURCE_TEST),
            |m| m.set_tpcd_metadata_cohort(TpcdMetadataCohort::GRACE_PERIOD_FORCED_OFF),
            |m| m.set_tpcd_metadata_elected_dtrp(42),
            |m| m.set_autorevocation_bypassed_by_user(true),
        ];

        for modifier in modifiers {
            modifier(&mut m1);
            assert_ne!(m1, m2);
            m1 = m2.clone();
            assert_eq!(m1, m2);
        }
    }

    #[test]
    fn clone() {
        let mut metadata = RuleMetaData::default();
        metadata.set_last_modified(at_secs(123));
        metadata.set_last_used(at_secs(234));
        metadata.set_last_visited(at_secs(345));
        metadata.set_expiration_and_lifetime(at_secs(456), TimeDelta::from_days(2));
        metadata.set_session_model(SessionModel::USER_SESSION);
        metadata.set_tpcd_metadata_rule_source(TpcdMetadataRuleSource::SOURCE_TEST);
        metadata.set_tpcd_metadata_cohort(TpcdMetadataCohort::GRACE_PERIOD_FORCED_OFF);
        metadata.set_tpcd_metadata_elected_dtrp(42);
        metadata.set_autorevocation_bypassed_by_user(true);

        let clone = metadata.clone();
        assert_eq!(metadata, clone);
    }
}
