// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/multidevice_setup/feature_state_manager.{h,cc}`.
//!
//! The C++ class is a base class: the derived class reports the feature states
//! and enables or disables a feature. Here the derived type implements
//! [`FeatureStateManager`] and keeps a [`FeatureStateManagerBase`], which holds
//! the observers.

use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_mojom::chromeos::ash::services::multidevice_setup::public::mojom::multidevice_setup::{
    Feature, FeatureState,
};

/// `FeatureStateManager::FeatureStatesMap`. It is sorted, as `base::flat_map`.
pub type FeatureStatesMap = BTreeMap<Feature, FeatureState>;

/// `FeatureStateManager::Observer`.
pub trait FeatureStateManagerObserver {
    /// Called when one or more features have changed state.
    fn on_feature_states_change(&self, feature_states_map: &FeatureStatesMap);
}

/// The observers of a feature state manager. They are held weakly.
#[derive(Default)]
pub struct FeatureStateManagerBase {
    observer_list: ObserverList<dyn FeatureStateManagerObserver>,
}

impl FeatureStateManagerBase {
    /// Creates a manager base with no observers.
    pub fn new() -> Self {
        Self::default()
    }

    /// `NotifyFeatureStatesChange()`: calls each observer with `feature_states_map`.
    pub fn notify_feature_states_change(&self, feature_states_map: &FeatureStatesMap) {
        self.observer_list
            .notify(|observer| observer.on_feature_states_change(feature_states_map));
    }
}

/// `FeatureStateManager`.
pub trait FeatureStateManager {
    /// The state that this manager keeps for its observers.
    fn base(&self) -> &FeatureStateManagerBase;

    /// `GetFeatureStates()`: the state of each feature.
    fn get_feature_states(&self) -> FeatureStatesMap;

    /// `PerformSetFeatureEnabledState()`: enables or disables the feature. The
    /// caller has already checked that the state can be changed.
    fn perform_set_feature_enabled_state(&mut self, feature: Feature, enabled: bool);

    /// `SetFeatureEnabledState()`: attempts to enable or disable `feature`.
    /// Returns whether the operation succeeded. The state can only be changed
    /// from `kEnabledByUser` to disabled, or from `kDisabledByUser` to enabled.
    fn set_feature_enabled_state(&mut self, feature: Feature, enabled: bool) -> bool {
        // A feature that is missing from the map has the default state, as
        // `operator[]` of the C++ map gives.
        let state = self
            .get_feature_states()
            .get(&feature)
            .copied()
            .unwrap_or_default();
        // Changing the state is only allowed when changing from enabled to
        // disabled or disabled to enabled.
        if (state == FeatureState::kEnabledByUser && !enabled)
            || (state == FeatureState::kDisabledByUser && enabled)
        {
            self.perform_set_feature_enabled_state(feature, enabled);
            return true;
        }
        false
    }

    /// `AddObserver()`. The manager holds the observer weakly.
    fn add_observer(&self, observer: &Rc<dyn FeatureStateManagerObserver>) {
        self.base().observer_list.add(observer);
    }

    /// `RemoveObserver()`.
    fn remove_observer(&self, observer: &Rc<dyn FeatureStateManagerObserver>) {
        self.base().observer_list.remove(observer);
    }
}

/// Formats a feature states map as the C++ `operator<<` does: one entry per
/// line, between braces. The names are the Rust names of the enums, since the
/// mojom enums have no `operator<<` in this tree.
pub fn format_feature_states_map(map: &FeatureStatesMap) -> String {
    let mut text = String::from("{\n");
    for (feature, state) in map {
        text.push_str(&format!("  {feature:?}: {state:?},\n"));
    }
    text.push('}');
    text
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    struct FakeManager {
        base: FeatureStateManagerBase,
        states: FeatureStatesMap,
        performed: RefCell<Vec<(Feature, bool)>>,
    }

    impl FeatureStateManager for FakeManager {
        fn base(&self) -> &FeatureStateManagerBase {
            &self.base
        }

        fn get_feature_states(&self) -> FeatureStatesMap {
            self.states.clone()
        }

        fn perform_set_feature_enabled_state(&mut self, feature: Feature, enabled: bool) {
            self.performed.borrow_mut().push((feature, enabled));
        }
    }

    struct CountingObserver {
        calls: Cell<usize>,
    }

    impl FeatureStateManagerObserver for CountingObserver {
        fn on_feature_states_change(&self, feature_states_map: &FeatureStatesMap) {
            assert_eq!(feature_states_map.len(), 1);
            self.calls.set(self.calls.get() + 1);
        }
    }

    fn manager(state: FeatureState) -> FakeManager {
        let mut states = FeatureStatesMap::new();
        states.insert(Feature::kInstantTethering, state);
        FakeManager {
            base: FeatureStateManagerBase::new(),
            states,
            performed: RefCell::new(Vec::new()),
        }
    }

    #[test]
    fn set_feature_enabled_state_changes_only_user_states() {
        let mut enabled_by_user = manager(FeatureState::kEnabledByUser);
        assert!(enabled_by_user.set_feature_enabled_state(Feature::kInstantTethering, false));
        assert!(!enabled_by_user.set_feature_enabled_state(Feature::kInstantTethering, true));

        let mut disabled_by_user = manager(FeatureState::kDisabledByUser);
        assert!(disabled_by_user.set_feature_enabled_state(Feature::kInstantTethering, true));
        assert!(!disabled_by_user.set_feature_enabled_state(Feature::kInstantTethering, false));

        assert_eq!(
            *enabled_by_user.performed.borrow(),
            vec![(Feature::kInstantTethering, false)]
        );
        assert_eq!(
            *disabled_by_user.performed.borrow(),
            vec![(Feature::kInstantTethering, true)]
        );
    }

    #[test]
    fn missing_feature_is_not_changed() {
        let mut empty = FakeManager {
            base: FeatureStateManagerBase::new(),
            states: FeatureStatesMap::new(),
            performed: RefCell::new(Vec::new()),
        };
        assert!(!empty.set_feature_enabled_state(Feature::kInstantTethering, true));
        assert!(empty.performed.borrow().is_empty());
    }

    #[test]
    fn observers_are_notified_until_removed() {
        let manager = manager(FeatureState::kEnabledByUser);
        let counting = Rc::new(CountingObserver {
            calls: Cell::new(0),
        });
        let observer: Rc<dyn FeatureStateManagerObserver> = counting.clone();
        manager.add_observer(&observer);
        let mut map = FeatureStatesMap::new();
        map.insert(Feature::kInstantTethering, FeatureState::kEnabledByUser);
        manager.base().notify_feature_states_change(&map);
        assert_eq!(1, counting.calls.get());
        manager.remove_observer(&observer);
        manager.base().notify_feature_states_change(&map);
        assert_eq!(1, counting.calls.get());
    }

    #[test]
    fn format_lists_each_entry_between_braces() {
        let mut map = FeatureStatesMap::new();
        map.insert(Feature::kInstantTethering, FeatureState::kEnabledByUser);
        let text = format_feature_states_map(&map);
        assert!(text.starts_with("{\n  "));
        assert!(text.ends_with(",\n}"));
        assert_eq!(FeatureStatesMap::new().len(), 0);
        assert_eq!(format_feature_states_map(&FeatureStatesMap::new()), "{\n}");
    }
}
