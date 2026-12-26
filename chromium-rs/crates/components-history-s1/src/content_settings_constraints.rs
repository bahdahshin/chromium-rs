// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/content_settings/core/common/content_settings_constraints.{h,cc}`.

use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_mojom::components::content_settings::core::common::content_settings_enums::SessionModel;

/// `content_settings::ContentSettingConstraints`: how a setting expires and
/// which session model it uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentSettingConstraints {
    /// The time this value was constructed. Copies keep it.
    created_at: Time,
    /// The lifetime of the setting. Zero means the setting does not expire.
    lifetime: TimeDelta,
    session_model: SessionModel,
    track_last_visit_for_autoexpiration: bool,
    ephemeral_clears_persistent_grant: bool,
}

impl ContentSettingConstraints {
    /// `ContentSettingConstraints(base::Time now)`: constraints with the
    /// default values, created at `now`.
    pub fn new(now: Time) -> Self {
        Self {
            created_at: now,
            lifetime: TimeDelta::ZERO,
            session_model: SessionModel::DURABLE,
            track_last_visit_for_autoexpiration: false,
            ephemeral_clears_persistent_grant: false,
        }
    }

    /// `ContentSettingConstraints()`: the default constructor, which takes
    /// `base::Time::Now()`. The time comes from `clock`, since there is no
    /// global clock here.
    pub fn new_now(clock: &dyn Clock) -> Self {
        Self::new(clock.now())
    }

    /// `expiration()`. Returns the null time when the setting does not expire.
    pub fn expiration(&self) -> Time {
        if self.lifetime == TimeDelta::ZERO {
            return Time::default();
        }
        Time::from_origin(self.created_at.since_origin() + self.lifetime)
    }

    pub fn lifetime(&self) -> TimeDelta {
        self.lifetime
    }

    /// `set_lifetime`. The lifetime must not be negative.
    ///
    /// # Panics
    ///
    /// Panics if `lifetime` is negative, as the C++ `CHECK_GE` does.
    pub fn set_lifetime(&mut self, lifetime: TimeDelta) {
        assert!(lifetime >= TimeDelta::ZERO, "lifetime must be nonnegative");
        self.lifetime = lifetime;
    }

    pub fn session_model(&self) -> SessionModel {
        self.session_model
    }

    pub fn set_session_model(&mut self, model: SessionModel) {
        self.session_model = model;
    }

    pub fn track_last_visit_for_autoexpiration(&self) -> bool {
        self.track_last_visit_for_autoexpiration
    }

    pub fn set_track_last_visit_for_autoexpiration(&mut self, track: bool) {
        self.track_last_visit_for_autoexpiration = track;
    }

    pub fn set_ephemeral_clears_persistent_grant(
        &mut self,
        ephemeral_clears_persistent_grant: bool,
    ) {
        self.ephemeral_clears_persistent_grant = ephemeral_clears_persistent_grant;
    }

    pub fn ephemeral_clears_persistent_grant(&self) -> bool {
        self.ephemeral_clears_persistent_grant
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::time::TimeDelta;

    use super::*;

    fn constraints() -> ContentSettingConstraints {
        let mut constraints = ContentSettingConstraints::new(Time::default());
        constraints.set_lifetime(TimeDelta::from_secs(1234));
        constraints.set_session_model(SessionModel::USER_SESSION);
        constraints.set_track_last_visit_for_autoexpiration(true);
        constraints
    }

    #[test]
    fn clone() {
        let constraints = constraints();
        let mut different = constraints.clone();
        assert_eq!(constraints, different);
        assert_eq!(constraints.lifetime(), different.lifetime());
        assert_eq!(constraints.session_model(), different.session_model());
        assert_eq!(
            constraints.track_last_visit_for_autoexpiration(),
            different.track_last_visit_for_autoexpiration()
        );
        different.set_lifetime(TimeDelta::from_days(1));
        assert_ne!(constraints, different);
    }

    #[test]
    fn move_ctor() {
        let constraints = constraints();
        let clone = constraints.clone();
        // A Rust move leaves nothing to inspect in the source.
        let mut moved = constraints;
        assert_eq!(clone, moved);
        moved.set_lifetime(TimeDelta::from_days(1));
        assert_ne!(clone, moved);
    }
}
