// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/settings_enabled_observer.{h,cc}`.
//!
//! The C++ class is a base class: a consumer derives from it and overrides
//! `OnChangeInFeatureCurrentlyEnabledState`. Here the consumer keeps a
//! [`SettingsEnabledObserver`] for the feature, and implements
//! [`OnChangeInFeatureCurrentlyEnabledState`] for its own type.

use components_optimization_guide_s1::feature_keys::UserVisibleFeatureKey;

/// `SettingsEnabledObserver`: the feature that a consumer watches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingsEnabledObserver {
    feature: UserVisibleFeatureKey,
}

impl SettingsEnabledObserver {
    /// `SettingsEnabledObserver(UserVisibleFeatureKey feature)`.
    pub fn new(feature: UserVisibleFeatureKey) -> Self {
        Self { feature }
    }

    /// `feature()`.
    pub fn feature(&self) -> UserVisibleFeatureKey {
        self.feature
    }
}

/// The callback of `SettingsEnabledObserver`. The default does nothing, as the
/// C++ method does.
pub trait OnChangeInFeatureCurrentlyEnabledState {
    /// Called whenever the enabled state of the feature is changed.
    /// `is_now_enabled` is the current state of the feature. This can run
    /// without the state changing. It is not called when the observer is added,
    /// so a consumer checks the state itself.
    fn on_change_in_feature_currently_enabled_state(&self, _is_now_enabled: bool) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct Counting {
        observer: SettingsEnabledObserver,
        last: Cell<Option<bool>>,
    }

    impl OnChangeInFeatureCurrentlyEnabledState for Counting {
        fn on_change_in_feature_currently_enabled_state(&self, is_now_enabled: bool) {
            self.last.set(Some(is_now_enabled));
        }
    }

    #[test]
    fn keeps_its_feature() {
        let observer = SettingsEnabledObserver::new(UserVisibleFeatureKey::Compose);
        assert_eq!(observer.feature(), UserVisibleFeatureKey::Compose);
    }

    #[test]
    fn default_callback_does_nothing() {
        struct Plain;
        impl OnChangeInFeatureCurrentlyEnabledState for Plain {}
        Plain.on_change_in_feature_currently_enabled_state(true);
    }

    #[test]
    fn consumer_receives_the_state() {
        let counting = Counting {
            observer: SettingsEnabledObserver::new(UserVisibleFeatureKey::Compose),
            last: Cell::new(None),
        };
        counting.on_change_in_feature_currently_enabled_state(false);
        assert_eq!(counting.last.get(), Some(false));
        assert_eq!(counting.observer.feature(), UserVisibleFeatureKey::Compose);
    }
}
