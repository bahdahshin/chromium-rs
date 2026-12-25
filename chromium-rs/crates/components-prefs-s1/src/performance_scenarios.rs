// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `performance_scenarios`, from
//! `components/performance_manager/scenario_api/performance_scenarios.h` and
//! `.cc`.
//!
//! The scenario state lives in shared memory, from
//! `performance_scenario_memory.h`, which is not in this crate. So
//! `get_loading_scenario`, `get_input_scenario`, `current_scenarios_match`
//! and the state lookup are missing. The sets are `BTreeSet`s, in place of
//! `base::EnumSet`.

use std::any::Any;
use std::collections::BTreeSet;
use std::ops::Deref;
use std::rc::Rc;

/// What the page is loading.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LoadingScenario {
    NoPageLoading = 0,
    BackgroundPageLoading,
    VisiblePageLoading,
    FocusedPageLoading,
}

/// A set of loading scenarios. Empty means any.
pub type LoadingScenarios = BTreeSet<LoadingScenario>;

/// What the user is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InputScenario {
    NoInput = 0,
    Typing,
    Tap,
    Scroll,
}

/// A set of input scenarios. Empty means any.
pub type InputScenarios = BTreeSet<InputScenario>;

/// Where a scenario applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ScenarioScope {
    CurrentProcess,
    Global,
}

/// A set of scopes.
pub type ScenarioScopes = BTreeSet<ScenarioScope>;

/// A combination of loading and input scenarios to match against.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScenarioPattern {
    pub loading: LoadingScenarios,
    pub input: InputScenarios,
}

/// `kDefaultIdleScenarios`: no input, and no loading or background loading.
pub fn default_idle_scenarios() -> ScenarioPattern {
    ScenarioPattern {
        loading: BTreeSet::from([
            LoadingScenario::NoPageLoading,
            LoadingScenario::BackgroundPageLoading,
        ]),
        input: BTreeSet::from([InputScenario::NoInput]),
    }
}

/// `SharedAtomicRef<T>`: a reference to a value that keeps its owner alive.
/// `keep_alive` stands in for the `RefCountedScenarioMapping` in C++.
pub struct SharedAtomicRef<'a, T> {
    _keep_alive: Option<Rc<dyn Any>>,
    wrapped: &'a T,
}

impl<'a, T> SharedAtomicRef<'a, T> {
    pub fn new(keep_alive: Option<Rc<dyn Any>>, wrapped: &'a T) -> Self {
        Self {
            _keep_alive: keep_alive,
            wrapped,
        }
    }

    pub fn get(&self) -> &T {
        self.wrapped
    }
}

/// `operator*` and `operator->`.
impl<T> Deref for SharedAtomicRef<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        self.wrapped
    }
}

/// Whether `loading_scenario` and `input_scenario` match `pattern`. An empty
/// set in the pattern matches anything.
pub fn scenarios_match(
    loading_scenario: LoadingScenario,
    input_scenario: InputScenario,
    pattern: &ScenarioPattern,
) -> bool {
    let loading_matches = pattern.loading.is_empty() || pattern.loading.contains(&loading_scenario);
    let input_matches = pattern.input.is_empty() || pattern.input.contains(&input_scenario);
    loading_matches && input_matches
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_sets_match_anything() {
        let pattern = ScenarioPattern::default();
        assert!(scenarios_match(
            LoadingScenario::FocusedPageLoading,
            InputScenario::Scroll,
            &pattern
        ));
    }

    #[test]
    fn idle_pattern_matches_only_idle_states() {
        let idle = default_idle_scenarios();
        assert!(scenarios_match(
            LoadingScenario::NoPageLoading,
            InputScenario::NoInput,
            &idle
        ));
        assert!(scenarios_match(
            LoadingScenario::BackgroundPageLoading,
            InputScenario::NoInput,
            &idle
        ));
        assert!(!scenarios_match(
            LoadingScenario::VisiblePageLoading,
            InputScenario::NoInput,
            &idle
        ));
        assert!(!scenarios_match(
            LoadingScenario::NoPageLoading,
            InputScenario::Typing,
            &idle
        ));
    }

    #[test]
    fn shared_ref_reads_the_wrapped_value() {
        let value = 7u8;
        let owner: Rc<dyn Any> = Rc::new(());
        let reference = SharedAtomicRef::new(Some(owner), &value);
        assert_eq!(7, *reference.get());
        assert_eq!(7, *reference);
    }
}
