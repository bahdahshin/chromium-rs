// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `performance_scenarios`, from
//! `components/performance_manager/scenario_api/performance_scenarios.h` and
//! `.cc`.
//!
//! The scenario state lives in shared memory, from
//! `performance_scenario_memory.h`, which is not in this crate. The
//! [`ScenarioMemory`] trait stands for it, and the caller supplies it. The sets
//! are `BTreeSet`s, in place of `base::EnumSet`.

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

/// The shared scenario memory, `RefCountedScenarioMapping` and
/// `ScenarioState` in `performance_scenario_memory.h`. That header is not in
/// the crates, so the caller supplies the memory as this trait.
pub trait ScenarioMemory {
    /// `GetScenarioMappingForScope()` and the state that it holds: the loading
    /// and input scenarios of `scope`. Returns `None` when there is no mapping
    /// for `scope`, which the C++ shows as a null pointer. The C++ atomics are
    /// read where they live in shared memory. Here each call reads them once.
    fn current_scenarios(&self, scope: ScenarioScope) -> Option<(LoadingScenario, InputScenario)>;
}

/// `GetScenarioStateFromMapping()`: the state of a mapping, or the dummy state
/// when there is none. The dummy is all zeros, as the C++ `constinit` value is.
pub fn get_scenario_state_from_mapping(
    state: Option<(LoadingScenario, InputScenario)>,
) -> (LoadingScenario, InputScenario) {
    state.unwrap_or((LoadingScenario::NoPageLoading, InputScenario::NoInput))
}

/// `GetLoadingScenario()`. The C++ returns a reference to the atomic that
/// stays live. Here the value is read once, as with `load()` in C++.
pub fn get_loading_scenario(memory: &dyn ScenarioMemory, scope: ScenarioScope) -> LoadingScenario {
    get_scenario_state_from_mapping(memory.current_scenarios(scope)).0
}

/// `GetInputScenario()`. Like [`get_loading_scenario`], the value is read once.
pub fn get_input_scenario(memory: &dyn ScenarioMemory, scope: ScenarioScope) -> InputScenario {
    get_scenario_state_from_mapping(memory.current_scenarios(scope)).1
}

/// `CurrentScenariosMatch()`: whether the current scenarios of `scope` match
/// `pattern`.
pub fn current_scenarios_match(
    memory: &dyn ScenarioMemory,
    scope: ScenarioScope,
    pattern: ScenarioPattern,
) -> bool {
    let (loading, input) = get_scenario_state_from_mapping(memory.current_scenarios(scope));
    scenarios_match(loading, input, &pattern)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A memory where the global scope is focused and typing, and the current
    /// process has no mapping.
    struct GlobalOnly;

    impl ScenarioMemory for GlobalOnly {
        fn current_scenarios(
            &self,
            scope: ScenarioScope,
        ) -> Option<(LoadingScenario, InputScenario)> {
            match scope {
                ScenarioScope::Global => {
                    Some((LoadingScenario::FocusedPageLoading, InputScenario::Typing))
                }
                ScenarioScope::CurrentProcess => None,
            }
        }
    }

    #[test]
    fn scenarios_are_read_from_the_memory_of_the_scope() {
        assert_eq!(
            get_loading_scenario(&GlobalOnly, ScenarioScope::Global),
            LoadingScenario::FocusedPageLoading
        );
        assert_eq!(
            get_input_scenario(&GlobalOnly, ScenarioScope::Global),
            InputScenario::Typing
        );
    }

    #[test]
    fn a_scope_without_a_mapping_has_the_dummy_state() {
        assert_eq!(
            get_loading_scenario(&GlobalOnly, ScenarioScope::CurrentProcess),
            LoadingScenario::NoPageLoading
        );
        assert!(current_scenarios_match(
            &GlobalOnly,
            ScenarioScope::CurrentProcess,
            default_idle_scenarios()
        ));
        assert!(!current_scenarios_match(
            &GlobalOnly,
            ScenarioScope::Global,
            default_idle_scenarios()
        ));
    }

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
