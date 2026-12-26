// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A stand-in for `base::FieldTrialList` and `base::FieldTrial`
//! (`base/metrics/field_trial.h`).
//!
//! That file is not in this slice, and `SeedReaderWriter` needs the group
//! selection of the seed file trial. This module keeps what is used: a trial
//! with a total probability, groups with probabilities, group choice from an
//! entropy value, and a lookup of the group name by trial name.
//!
//! The C++ list is process-wide. Here it is per thread, so that tests that run
//! on different threads do not share trials. [`FieldTrialList::reset_for_testing`]
//! clears it, as `ScopedFeatureList` does in the C++ tests.
//!
//! This is not a port, and it is not counted in `PORTED.tsv`.

use std::cell::RefCell;
use std::collections::BTreeMap;

use components_variations_s1::entropy_provider::EntropyProvider;

/// `FieldTrial::Probability`.
pub type Probability = u32;

/// `FieldTrial::GetGroupBoundaryValue()`: the value in `[0, divisor)` that the
/// entropy falls on. A small epsilon makes the conversion of boundary values
/// consistent, as in C++.
fn group_boundary_value(divisor: Probability, entropy_value: f64) -> Probability {
    const EPSILON: f64 = 1e-8;
    // `static_cast` of a double to an integer truncates. Negative and NaN
    // entropy values do not occur: providers return a value in [0, 1).
    let result = (f64::from(divisor) * entropy_value + EPSILON) as Probability;
    result.min(divisor.saturating_sub(1))
}

#[derive(Debug)]
struct TrialState {
    divisor: Probability,
    default_group_name: String,
    random: Probability,
    accumulated: Probability,
    // `None` until the group is chosen.
    group_name: Option<String>,
}

thread_local! {
    static TRIALS: RefCell<BTreeMap<String, TrialState>> = const { RefCell::new(BTreeMap::new()) };
}

/// A handle to a trial in the list. Clones refer to the same trial.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldTrial {
    name: String,
}

impl FieldTrial {
    /// `FieldTrial::AppendGroup()`. The group that makes the accumulated
    /// probability pass the random value is chosen, if none was yet.
    ///
    /// # Panics
    ///
    /// Panics if the trial was removed from the list by
    /// [`FieldTrialList::reset_for_testing`].
    pub fn append_group(&self, group_name: &str, group_probability: Probability) {
        TRIALS.with(|trials| {
            let mut trials = trials.borrow_mut();
            let state = trials
                .get_mut(&self.name)
                .unwrap_or_else(|| panic!("field trial {} is not registered", self.name));
            state.accumulated = state.accumulated.saturating_add(group_probability);
            if state.group_name.is_none() && state.accumulated > state.random {
                state.group_name = Some(group_name.to_owned());
            }
        });
    }

    /// `FieldTrial::group_name()`: finalizes the choice, and returns the group.
    /// A trial whose choice is not made gets the default group.
    pub fn group_name(&self) -> String {
        TRIALS.with(|trials| {
            let mut trials = trials.borrow_mut();
            let Some(state) = trials.get_mut(&self.name) else {
                return String::new();
            };
            // `FinalizeGroupChoice()`: the default group, when no group has
            // crossed the random value.
            state.accumulated = state.divisor;
            state
                .group_name
                .get_or_insert_with(|| state.default_group_name.clone())
                .clone()
        })
    }
}

/// `base::FieldTrialList`: the trials of this thread.
pub struct FieldTrialList;

impl FieldTrialList {
    /// `FieldTrialList::TrialExists()`.
    pub fn trial_exists(trial_name: &str) -> bool {
        TRIALS.with(|trials| trials.borrow().contains_key(trial_name))
    }

    /// `FieldTrialList::FindFullName()`: the group name of the trial, after
    /// the choice is made. Empty if there is no such trial.
    pub fn find_full_name(trial_name: &str) -> String {
        if !Self::trial_exists(trial_name) {
            return String::new();
        }
        FieldTrial {
            name: trial_name.to_owned(),
        }
        .group_name()
    }

    /// `FieldTrialList::Find()`: the trial, if it exists.
    pub fn find(trial_name: &str) -> Option<FieldTrial> {
        Self::trial_exists(trial_name).then(|| FieldTrial {
            name: trial_name.to_owned(),
        })
    }

    /// `FieldTrialList::FactoryGetFieldTrial()` for a trial that is not
    /// forced. The entropy of `trial_name` decides the group, as in C++.
    ///
    /// # Panics
    ///
    /// Panics if the trial already exists. C++ allows this only for a trial
    /// that was forced, and this stand-in does not force trials.
    pub fn factory_get_field_trial(
        trial_name: &str,
        total_probability: Probability,
        default_group_name: &str,
        entropy_provider: &dyn EntropyProvider,
        randomization_seed: u32,
    ) -> FieldTrial {
        assert!(
            !Self::trial_exists(trial_name),
            "field trial {trial_name} already exists"
        );
        let entropy_value = entropy_provider.get_entropy_for_trial(trial_name, randomization_seed);
        let state = TrialState {
            divisor: total_probability,
            default_group_name: default_group_name.to_owned(),
            random: group_boundary_value(total_probability, entropy_value),
            accumulated: 0,
            group_name: None,
        };
        TRIALS.with(|trials| trials.borrow_mut().insert(trial_name.to_owned(), state));
        FieldTrial {
            name: trial_name.to_owned(),
        }
    }

    /// Removes every trial of this thread. Test-only.
    pub fn reset_for_testing() {
        TRIALS.with(|trials| trials.borrow_mut().clear());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FixedEntropy(f64);

    impl EntropyProvider for FixedEntropy {
        fn get_entropy_for_trial(&self, _trial_name: &str, _randomization_seed: u32) -> f64 {
            self.0
        }
    }

    #[test]
    fn last_group_is_chosen_at_the_top_entropy() {
        FieldTrialList::reset_for_testing();
        let trial = FieldTrialList::factory_get_field_trial(
            "T",
            100,
            "Default",
            &FixedEntropy(1.0 - 1e-8),
            1,
        );
        trial.append_group("Control", 0);
        trial.append_group("Launched", 100);
        assert_eq!(FieldTrialList::find_full_name("T"), "Launched");
    }

    #[test]
    fn default_group_when_no_group_is_reached() {
        FieldTrialList::reset_for_testing();
        let trial =
            FieldTrialList::factory_get_field_trial("U", 100, "Default", &FixedEntropy(0.5), 1);
        trial.append_group("A", 10);
        assert_eq!(FieldTrialList::find_full_name("U"), "Default");
        assert!(!FieldTrialList::trial_exists("V"));
        assert_eq!(FieldTrialList::find_full_name("V"), "");
    }

    #[test]
    fn choice_follows_entropy() {
        FieldTrialList::reset_for_testing();
        let trial = FieldTrialList::factory_get_field_trial("W", 100, "D", &FixedEntropy(0.25), 1);
        trial.append_group("A", 20);
        trial.append_group("B", 50);
        // The random value is 25: A ends at 20, which is not above 25, and B
        // ends at 70, which is.
        assert_eq!(trial.group_name(), "B");
    }
}
