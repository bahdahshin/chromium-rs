// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/variations/synthetic_trials_active_group_id_provider.{h,cc}`.
//!
//! The C++ class is a process-wide singleton guarded by a lock. Here the
//! singleton is one per thread, since its state is an `Rc`, and the lock is not
//! needed. Its C++ `UpdateCrashKeysWithSyntheticTrials` call is a trait,
//! [`SyntheticTrialCrashKeys`], because `variations_crash_keys.cc` is not ported.
//! The debug-only `groups_` of the C++ are kept in all builds.

use std::cell::RefCell;
use std::rc::Rc;

use components_safe_browsing_s4::synthetic_trials::{SyntheticTrialGroup, SyntheticTrialObserver};
use components_segmentation_platform_s5::variations::active_field_trials::{
    ActiveGroupId, SyntheticTrialsActiveGroupIdProvider as ActiveGroupIdsSource,
};

/// `UpdateCrashKeysWithSyntheticTrials`: the crash reports record the synthetic
/// trials. The caller supplies it.
pub trait SyntheticTrialCrashKeys {
    /// Updates the crash keys with the list of groups.
    fn update_with_synthetic_trials(&self, groups: &[SyntheticTrialGroup]);
}

/// Crash keys that are not set. Used by the singleton of
/// [`SyntheticTrialsActiveGroupIdProvider::get_instance`].
#[derive(Debug, Default)]
pub struct NoSyntheticTrialCrashKeys;

impl SyntheticTrialCrashKeys for NoSyntheticTrialCrashKeys {
    fn update_with_synthetic_trials(&self, _groups: &[SyntheticTrialGroup]) {}
}

#[derive(Default)]
struct ProviderState {
    group_ids: Vec<ActiveGroupId>,
    groups: Vec<SyntheticTrialGroup>,
}

/// `SyntheticTrialsActiveGroupIdProvider`: keeps the ids of the currently active
/// synthetic trial groups. It is a [`SyntheticTrialObserver`], which the
/// registry notifies.
pub struct SyntheticTrialsActiveGroupIdProvider {
    state: RefCell<ProviderState>,
    crash_keys: Box<dyn SyntheticTrialCrashKeys>,
}

thread_local! {
    static INSTANCE: Rc<SyntheticTrialsActiveGroupIdProvider> =
        Rc::new(SyntheticTrialsActiveGroupIdProvider::new(Box::new(NoSyntheticTrialCrashKeys)));
}

impl SyntheticTrialsActiveGroupIdProvider {
    /// The C++ constructor. `crash_keys` is called on each change.
    pub fn new(crash_keys: Box<dyn SyntheticTrialCrashKeys>) -> Self {
        SyntheticTrialsActiveGroupIdProvider {
            state: RefCell::new(ProviderState::default()),
            crash_keys,
        }
    }

    /// `GetInstance()`: the singleton of the current thread.
    pub fn get_instance() -> Rc<SyntheticTrialsActiveGroupIdProvider> {
        INSTANCE.with(Rc::clone)
    }

    /// `GetActiveGroupIds()`: the ids of the currently active groups.
    pub fn get_active_group_ids(&self) -> Vec<ActiveGroupId> {
        self.state.borrow().group_ids.clone()
    }

    /// `GetGroups()`: the full group information of the active groups.
    pub fn get_groups(&self) -> Vec<SyntheticTrialGroup> {
        self.state.borrow().groups.clone()
    }

    /// `ResetForTesting()`: clears the state.
    pub fn reset_for_testing(&self) {
        let mut state = self.state.borrow_mut();
        state.group_ids.clear();
        state.groups.clear();
    }
}

impl ActiveGroupIdsSource for SyntheticTrialsActiveGroupIdProvider {
    fn get_active_group_ids(&self) -> Vec<ActiveGroupId> {
        SyntheticTrialsActiveGroupIdProvider::get_active_group_ids(self)
    }
}

impl SyntheticTrialObserver for SyntheticTrialsActiveGroupIdProvider {
    fn on_synthetic_trials_changed(
        &self,
        _trials_updated: &[SyntheticTrialGroup],
        _trials_removed: &[SyntheticTrialGroup],
        groups: &[SyntheticTrialGroup],
    ) {
        {
            let mut state = self.state.borrow_mut();
            state.group_ids = groups.iter().map(SyntheticTrialGroup::id).collect();
            state.groups = groups.to_vec();
        }
        // Update the experiments list for crash reports.
        self.crash_keys.update_with_synthetic_trials(groups);
    }
}
