// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/persistent_synthetic_trial_observer.{h,cc}`.
//!
//! The C++ posts to the sequence that created the observer when it is called
//! from another sequence. Here the owner is the thread of the
//! [`TaskQueue`] that created it, and the work is posted with its
//! [`RemotePoster`]. The persistent profile is thread-local, so the work runs
//! on the owning thread.

use std::thread::{self, ThreadId};

use chromium_base::task::{RemotePoster, TaskQueue};
use components_metrics_s5::persistent_system_profile::GlobalPersistentSystemProfile;
use components_safe_browsing_s4::synthetic_trials::{
    SyntheticTrialAnnotationMode, SyntheticTrialGroup, SyntheticTrialObserver,
};

/// `metrics::PersistentSyntheticTrialObserver`: stores synthetic field trials
/// in the persistent system profile when they are updated.
pub struct PersistentSyntheticTrialObserver {
    poster: RemotePoster,
    owner: ThreadId,
}

impl PersistentSyntheticTrialObserver {
    /// Creates the observer on the current thread. `task_queue` is the queue
    /// that runs the observer's posted work, which is the current sequence in
    /// C++.
    pub fn new(task_queue: &TaskQueue) -> Self {
        Self {
            poster: task_queue.remote_poster(),
            owner: thread::current().id(),
        }
    }
}

/// `PersistSyntheticFieldTrials`. The removed trials go first, then the
/// updated ones are added when their annotation mode is `kCurrentLog`.
fn persist_synthetic_field_trials(
    trials_updated: &[SyntheticTrialGroup],
    trials_removed: &[SyntheticTrialGroup],
) {
    // Open issue crbug.com/345445618: handle the kNextLog annotation mode
    // properly, and when the annotation mode changes.
    GlobalPersistentSystemProfile::with_instance(|profile| {
        for removed in trials_removed {
            profile.remove_field_trial(removed.trial_name().as_bytes());
        }
        for updated in trials_updated {
            if updated.annotation_mode() == SyntheticTrialAnnotationMode::CurrentLog {
                profile.add_field_trial(
                    updated.trial_name().as_bytes(),
                    updated.group_name().as_bytes(),
                );
            }
        }
    });
}

impl SyntheticTrialObserver for PersistentSyntheticTrialObserver {
    /// `OnSyntheticTrialsChanged`. `groups` is not used, as in C++.
    fn on_synthetic_trials_changed(
        &self,
        trials_updated: &[SyntheticTrialGroup],
        trials_removed: &[SyntheticTrialGroup],
        _groups: &[SyntheticTrialGroup],
    ) {
        // Synthetic trials may be registered on any thread, so switch to the
        // owning thread before storing.
        if thread::current().id() == self.owner {
            persist_synthetic_field_trials(trials_updated, trials_removed);
        } else {
            let updated = trials_updated.to_vec();
            let removed = trials_removed.to_vec();
            self.poster
                .post(move || persist_synthetic_field_trials(&updated, &removed));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use chromium_proto::third_party::metrics_proto::system_profile::SystemProfileProto;
    use components_metrics_s5::persistent_memory_allocator::PersistentMemoryAllocator;
    use components_metrics_s5::persistent_system_profile::{
        GlobalPersistentSystemProfile, PersistentSystemProfile,
    };
    use components_safe_browsing_s4::synthetic_trials::{
        SyntheticTrialAnnotationMode, SyntheticTrialGroup, SyntheticTrialObserver,
    };
    use components_variations_s1::hashing::hash_name;

    use super::PersistentSyntheticTrialObserver;
    use crate::test_support::{LocalAllocator, TestPrimitives};

    /// `kAllocatorMemorySize`: 1 MiB.
    const ALLOCATOR_MEMORY_SIZE: usize = 1 << 20;

    /// The fixture of the C++ test: the allocator is registered with the
    /// global profile, and the profile has a client ID.
    struct Fixture {
        allocator: Rc<LocalAllocator>,
    }

    impl Fixture {
        fn new() -> Self {
            let allocator = Rc::new(LocalAllocator::new(ALLOCATOR_MEMORY_SIZE));
            let registered: Rc<dyn PersistentMemoryAllocator> = allocator.clone();
            GlobalPersistentSystemProfile::with_instance(|profile| {
                profile.register_persistent_allocator(Rc::clone(&registered));
            });
            let profile = SystemProfileProto {
                client_uuid: Some("id".to_owned()),
                ..SystemProfileProto::default()
            };
            GlobalPersistentSystemProfile::with_instance(|global| {
                global.set_system_profile(&profile, false);
            });
            Self { allocator }
        }

        /// `GetSystemProfile()`: the profile that is stored in the allocator.
        fn system_profile(&self) -> SystemProfileProto {
            let mut profile = SystemProfileProto::default();
            let found = PersistentSystemProfile::get_system_profile(
                &*self.allocator,
                Some(&mut profile),
                &TestPrimitives,
            );
            assert!(found, "the profile is in the allocator");
            profile
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let allocator: Rc<dyn PersistentMemoryAllocator> = self.allocator.clone();
            GlobalPersistentSystemProfile::with_instance(|profile| {
                profile.deregister_persistent_allocator(allocator.as_ref());
            });
        }
    }

    fn group(trial: &str, group: &str, mode: SyntheticTrialAnnotationMode) -> SyntheticTrialGroup {
        SyntheticTrialGroup::new(&TestPrimitives, trial, group, mode)
    }

    #[test]
    fn add_remove_trials() {
        let f = Fixture::new();
        let queue = TaskQueue::default();
        let observer = PersistentSyntheticTrialObserver::new(&queue);

        let group1 = group("Trial1", "Group1", SyntheticTrialAnnotationMode::CurrentLog);
        let group2 = group("Trial2", "Group2", SyntheticTrialAnnotationMode::NextLog);
        let group3 = group("Trial2", "Group3", SyntheticTrialAnnotationMode::CurrentLog);

        observer.on_synthetic_trials_changed(
            &[group1.clone(), group2.clone()],
            &[],
            &[group1.clone(), group2.clone()],
        );
        let profile = f.system_profile();
        assert_eq!(1, profile.field_trial.len());
        assert_eq!(
            hash_name(&TestPrimitives, "Trial1"),
            profile.field_trial[0].name_id.unwrap_or_default()
        );
        assert_eq!(
            hash_name(&TestPrimitives, "Group1"),
            profile.field_trial[0].group_id.unwrap_or_default()
        );

        observer.on_synthetic_trials_changed(
            std::slice::from_ref(&group3),
            std::slice::from_ref(&group1),
            std::slice::from_ref(&group3),
        );
        let profile = f.system_profile();
        assert_eq!(1, profile.field_trial.len());
        assert_eq!(
            hash_name(&TestPrimitives, "Trial2"),
            profile.field_trial[0].name_id.unwrap_or_default()
        );
        assert_eq!(
            hash_name(&TestPrimitives, "Group3"),
            profile.field_trial[0].group_id.unwrap_or_default()
        );
    }
}
