// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feature_engagement/internal/blocked_iph_features.h` and
//! `.cc`.
//!
//! The C++ class is a process-wide singleton guarded by a lock. Here the state
//! is [`BlockedIphFeatures`], and [`get_instance`] returns the singleton behind
//! a `Mutex`. The lock is the one the C++ methods require to be held.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use chromium_base::command_line::CommandLine;

/// `BlockedIphFeatures::kPropagateIPHForTestingSwitch`.
pub const PROPAGATE_IPH_FOR_TESTING_SWITCH: &str = "propagate-iph-for-testing";

/// `switches::kEnableFeatures` of `base/base_switches.h`.
const ENABLE_FEATURES_SWITCH: &str = "enable-features";

/// `BlockedIphFeatures`: which in-product help features are blocked.
#[derive(Debug, Default)]
pub struct BlockedIphFeatures {
    /// The number of entities that have requested blocking IPH by default.
    global_block_count: usize,
    /// The number of entities that allow each feature through a global block.
    allow_feature_counts: BTreeMap<String, usize>,
    /// Whether the command line was read already.
    read_from_command_line: bool,
}

impl BlockedIphFeatures {
    /// `BlockedIphFeatures()`.
    pub const fn new() -> Self {
        Self {
            global_block_count: 0,
            allow_feature_counts: BTreeMap::new(),
            read_from_command_line: false,
        }
    }

    /// `AreAnyFeaturesBlocked()`: whether any feature is blocked.
    pub fn are_any_features_blocked(&self) -> bool {
        self.global_block_count > 0
    }

    /// `IsFeatureBlocked()`. Every feature is blocked unless it is allowed.
    pub fn is_feature_blocked(&self, feature_name: &str) -> bool {
        // If nobody has requested blocks, then nothing is blocked.
        if self.global_block_count == 0 {
            return false;
        }

        // All features are blocked unless explicitly allowed.
        match self.allow_feature_counts.get(feature_name) {
            None => true,
            Some(&count) => count == 0,
        }
    }

    /// `MaybeWriteToCommandLine()`. Writes the allowed features to the
    /// propagate switch, and adds them to `--enable-features`.
    pub fn maybe_write_to_command_line(&self, command_line: &mut CommandLine) {
        if self.global_block_count == 0 {
            return;
        }

        let features: Vec<&str> = self
            .allow_feature_counts
            .iter()
            .filter(|(_, &count)| count > 0)
            .map(|(name, _)| name.as_str())
            .collect();

        let mut value_string = features.join(",");
        command_line.append_switch(PROPAGATE_IPH_FOR_TESTING_SWITCH, &value_string);
        if !features.is_empty() {
            if command_line.has_switch(ENABLE_FEATURES_SWITCH) {
                let old_value = command_line.switch_value(ENABLE_FEATURES_SWITCH).to_owned();
                if !old_value.is_empty() {
                    value_string = format!("{old_value},{value_string}");
                }
                command_line.remove_switch(ENABLE_FEATURES_SWITCH);
            }
            command_line.append_switch(ENABLE_FEATURES_SWITCH, &value_string);
        }
    }

    /// `IncrementGlobalBlockCount()`.
    fn increment_global_block_count(&mut self) {
        self.global_block_count += 1;
    }

    /// `DecrementGlobalBlockCount()`, used only by the test fake of
    /// `test::ScopedIphFeatureList`. The count is never taken below zero.
    #[cfg(test)]
    fn decrement_global_block_count(&mut self) {
        debug_assert!(self.global_block_count > 0);
        self.global_block_count = self.global_block_count.saturating_sub(1);
    }

    /// `IncrementFeatureAllowedCount()`.
    fn increment_feature_allowed_count(&mut self, feature_name: &str) {
        debug_assert!(!feature_name.is_empty());
        *self
            .allow_feature_counts
            .entry(feature_name.to_owned())
            .or_insert(0) += 1;
    }

    /// `DecrementFeatureAllowedCount()`, used only by the test fake of
    /// `test::ScopedIphFeatureList`. The count is never taken below zero.
    #[cfg(test)]
    fn decrement_feature_allowed_count(&mut self, feature_name: &str) {
        let count = self
            .allow_feature_counts
            .entry(feature_name.to_owned())
            .or_insert(0);
        debug_assert!(*count > 0);
        *count = count.saturating_sub(1);
    }

    /// `MaybeReadFromCommandLine()`. Reads the propagate switch of
    /// `command_line` once. The C++ reads the switch of the current process.
    fn maybe_read_from_command_line(&mut self, command_line: &CommandLine) {
        if self.read_from_command_line {
            return;
        }
        self.read_from_command_line = true;

        if command_line.has_switch(PROPAGATE_IPH_FOR_TESTING_SWITCH) {
            self.increment_global_block_count();
            let value = command_line.switch_value(PROPAGATE_IPH_FOR_TESTING_SWITCH);
            if !value.is_empty() {
                for feature_name in split_feature_list_string(value) {
                    if !feature_name.is_empty() {
                        self.increment_feature_allowed_count(feature_name);
                    }
                }
            }
        }
    }
}

/// `base::FeatureList::SplitFeatureListString()`: splits at commas, trims
/// ASCII whitespace, and drops the empty parts.
fn split_feature_list_string(input: &str) -> Vec<&str> {
    input
        .split(',')
        .map(chromium_base::strings::trim_ascii_whitespace)
        .filter(|part| !part.is_empty())
        .collect()
}

static INSTANCE: Mutex<BlockedIphFeatures> = Mutex::new(BlockedIphFeatures::new());

/// `BlockedIphFeatures::GetInstance()`, with the lock held by the caller. The
/// first call reads `command_line`, which the C++ reads from the current
/// process.
pub fn get_instance(command_line: &CommandLine) -> MutexGuard<'static, BlockedIphFeatures> {
    let mut guard = INSTANCE.lock().unwrap_or_else(PoisonError::into_inner);
    guard.maybe_read_from_command_line(command_line);
    guard
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chromium_base::feature::Feature;

    use super::*;

    const FEATURE1: Feature = Feature {
        name: "BlockedIphFeaturesTestFeature1",
        enabled_by_default: false,
    };
    const FEATURE2: Feature = Feature {
        name: "BlockedIphFeaturesTestFeature2",
        enabled_by_default: true,
    };
    const FEATURE3: Feature = Feature {
        name: "BlockedIphFeaturesTestFeature3",
        enabled_by_default: false,
    };

    /// A fake of `test::ScopedIphFeatureList`. It changes the counts of the
    /// shared state in the same way, and ends them when it is dropped. The
    /// feature-enabling part is not needed: these tests check only the blocks.
    struct ScopedIphFeatureList {
        shared: Arc<Mutex<BlockedIphFeatures>>,
        added_features: Vec<String>,
        active: bool,
    }

    impl ScopedIphFeatureList {
        fn new(shared: Arc<Mutex<BlockedIphFeatures>>) -> Self {
            Self {
                shared,
                added_features: Vec::new(),
                active: false,
            }
        }

        fn init_with_no_features_allowed(&mut self) {
            self.init_common(&[]);
        }

        fn init_and_enable_features(&mut self, features: &[&Feature]) {
            let names: Vec<&str> = features.iter().map(|feature| feature.name).collect();
            self.init_common(&names);
        }

        fn init_common(&mut self, names: &[&str]) {
            assert!(!self.active);
            assert!(self.added_features.is_empty());
            self.active = true;
            let mut state = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
            state.increment_global_block_count();
            for name in names {
                if !self.added_features.iter().any(|added| added == name) {
                    self.added_features.push((*name).to_owned());
                    state.increment_feature_allowed_count(name);
                }
            }
        }
    }

    impl Drop for ScopedIphFeatureList {
        fn drop(&mut self) {
            if !self.active {
                return;
            }
            self.active = false;
            let mut state = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
            for name in &self.added_features {
                state.decrement_feature_allowed_count(name);
            }
            self.added_features.clear();
            state.decrement_global_block_count();
        }
    }

    fn new_shared() -> Arc<Mutex<BlockedIphFeatures>> {
        Arc::new(Mutex::new(BlockedIphFeatures::new()))
    }

    fn no_command_line() -> CommandLine {
        CommandLine::from_argv(["program"])
    }

    #[test]
    fn is_feature_blocked_default_value() {
        let shared = new_shared();
        let blocked = shared.lock().unwrap_or_else(PoisonError::into_inner);
        // Allowed should be irrespective of enabled or disabled.
        assert!(!blocked.are_any_features_blocked());
        assert!(!blocked.is_feature_blocked(FEATURE1.name));
        assert!(!blocked.is_feature_blocked(FEATURE2.name));
    }

    #[test]
    fn is_feature_blocked_with_empty_scope() {
        let shared = new_shared();
        {
            let mut list = ScopedIphFeatureList::new(Arc::clone(&shared));
            list.init_with_no_features_allowed();

            // Blocked should be irrespective of enabled or disabled.
            let blocked = shared.lock().unwrap_or_else(PoisonError::into_inner);
            assert!(blocked.are_any_features_blocked());
            assert!(blocked.is_feature_blocked(FEATURE1.name));
            assert!(blocked.is_feature_blocked(FEATURE2.name));
        }
        {
            // Now no one is blocking IPH.
            let blocked = shared.lock().unwrap_or_else(PoisonError::into_inner);
            assert!(!blocked.are_any_features_blocked());
            assert!(!blocked.is_feature_blocked(FEATURE1.name));
            assert!(!blocked.is_feature_blocked(FEATURE2.name));
        }
    }

    #[test]
    fn is_feature_blocked_inner_scope_has_exception() {
        let shared = new_shared();
        let mut list1 = ScopedIphFeatureList::new(Arc::clone(&shared));
        list1.init_with_no_features_allowed();
        {
            let mut list2 = ScopedIphFeatureList::new(Arc::clone(&shared));
            list2.init_and_enable_features(&[&FEATURE1]);

            let blocked = shared.lock().unwrap_or_else(PoisonError::into_inner);
            // This feature is explicitly allowed.
            assert!(!blocked.is_feature_blocked(FEATURE1.name));
            assert!(blocked.is_feature_blocked(FEATURE2.name));
        }
        {
            // Now no features are allowed.
            let blocked = shared.lock().unwrap_or_else(PoisonError::into_inner);
            assert!(blocked.is_feature_blocked(FEATURE1.name));
            assert!(blocked.is_feature_blocked(FEATURE2.name));
        }
    }

    #[test]
    fn is_feature_blocked_outer_scope_has_exception() {
        let shared = new_shared();
        let mut list1 = ScopedIphFeatureList::new(Arc::clone(&shared));
        list1.init_and_enable_features(&[&FEATURE1]);
        {
            let mut list2 = ScopedIphFeatureList::new(Arc::clone(&shared));
            list2.init_with_no_features_allowed();

            let blocked = shared.lock().unwrap_or_else(PoisonError::into_inner);
            // This feature is explicitly allowed.
            assert!(!blocked.is_feature_blocked(FEATURE1.name));
            assert!(blocked.is_feature_blocked(FEATURE2.name));
        }
        {
            // The allowed feature persists.
            let blocked = shared.lock().unwrap_or_else(PoisonError::into_inner);
            assert!(!blocked.is_feature_blocked(FEATURE1.name));
            assert!(blocked.is_feature_blocked(FEATURE2.name));
        }
    }

    #[test]
    fn is_feature_blocked_multiple_exceptions() {
        let shared = new_shared();
        let mut list1 = ScopedIphFeatureList::new(Arc::clone(&shared));
        list1.init_and_enable_features(&[&FEATURE1]);
        {
            let mut list2 = ScopedIphFeatureList::new(Arc::clone(&shared));
            list2.init_and_enable_features(&[&FEATURE2]);

            let blocked = shared.lock().unwrap_or_else(PoisonError::into_inner);
            // Both features are allowed.
            assert!(!blocked.is_feature_blocked(FEATURE1.name));
            assert!(!blocked.is_feature_blocked(FEATURE2.name));
        }
        {
            // The outer allowed feature persists.
            let blocked = shared.lock().unwrap_or_else(PoisonError::into_inner);
            assert!(!blocked.is_feature_blocked(FEATURE1.name));
            assert!(blocked.is_feature_blocked(FEATURE2.name));
        }
    }

    #[test]
    fn maybe_write_to_command_line_with_no_blocking() {
        let blocked = BlockedIphFeatures::new();
        let mut command_line = no_command_line();
        blocked.maybe_write_to_command_line(&mut command_line);
        assert!(!command_line.has_switch(PROPAGATE_IPH_FOR_TESTING_SWITCH));
        assert!(!command_line.has_switch(ENABLE_FEATURES_SWITCH));
    }

    #[test]
    fn maybe_write_to_command_line_blocking_all_iph() {
        let shared = new_shared();
        let mut list = ScopedIphFeatureList::new(Arc::clone(&shared));
        list.init_with_no_features_allowed();

        let blocked = shared.lock().unwrap_or_else(PoisonError::into_inner);
        let mut command_line = no_command_line();
        blocked.maybe_write_to_command_line(&mut command_line);
        assert!(command_line.has_switch(PROPAGATE_IPH_FOR_TESTING_SWITCH));
        assert!(command_line
            .switch_value(PROPAGATE_IPH_FOR_TESTING_SWITCH)
            .is_empty());
        assert!(!command_line.has_switch(ENABLE_FEATURES_SWITCH));
    }

    #[test]
    fn maybe_write_to_command_line_blocking_all_but_one_iph() {
        let shared = new_shared();
        let mut list = ScopedIphFeatureList::new(Arc::clone(&shared));
        list.init_and_enable_features(&[&FEATURE1]);

        let blocked = shared.lock().unwrap_or_else(PoisonError::into_inner);
        let mut command_line = no_command_line();
        blocked.maybe_write_to_command_line(&mut command_line);
        assert!(command_line.has_switch(PROPAGATE_IPH_FOR_TESTING_SWITCH));
        assert_eq!(
            command_line.switch_value(PROPAGATE_IPH_FOR_TESTING_SWITCH),
            FEATURE1.name
        );
        assert!(command_line.has_switch(ENABLE_FEATURES_SWITCH));
        assert_eq!(
            command_line.switch_value(ENABLE_FEATURES_SWITCH),
            FEATURE1.name
        );
    }

    #[test]
    fn maybe_write_to_command_line_blocking_all_but_two_iph() {
        let shared = new_shared();
        let mut list = ScopedIphFeatureList::new(Arc::clone(&shared));
        list.init_and_enable_features(&[&FEATURE1, &FEATURE2]);

        let blocked = shared.lock().unwrap_or_else(PoisonError::into_inner);
        let mut command_line = no_command_line();
        blocked.maybe_write_to_command_line(&mut command_line);
        let expected = format!("{},{}", FEATURE1.name, FEATURE2.name);
        assert!(command_line.has_switch(PROPAGATE_IPH_FOR_TESTING_SWITCH));
        assert_eq!(
            command_line.switch_value(PROPAGATE_IPH_FOR_TESTING_SWITCH),
            expected
        );
        assert!(command_line.has_switch(ENABLE_FEATURES_SWITCH));
        assert_eq!(command_line.switch_value(ENABLE_FEATURES_SWITCH), expected);
    }

    #[test]
    fn maybe_write_to_command_line_previously_had_enabled_features() {
        let shared = new_shared();
        let mut list = ScopedIphFeatureList::new(Arc::clone(&shared));
        list.init_and_enable_features(&[&FEATURE2]);

        let blocked = shared.lock().unwrap_or_else(PoisonError::into_inner);
        let mut command_line = no_command_line();

        // Feature 1 is added to the general enabled list.
        command_line.append_switch(ENABLE_FEATURES_SWITCH, FEATURE1.name);
        blocked.maybe_write_to_command_line(&mut command_line);

        // Only the explicitly allowed IPH is in the propagate switch.
        assert!(command_line.has_switch(PROPAGATE_IPH_FOR_TESTING_SWITCH));
        assert_eq!(
            command_line.switch_value(PROPAGATE_IPH_FOR_TESTING_SWITCH),
            FEATURE2.name
        );

        // Both values are in the final enabled features argument.
        assert!(command_line.has_switch(ENABLE_FEATURES_SWITCH));
        let expected = format!("{},{}", FEATURE1.name, FEATURE2.name);
        assert_eq!(command_line.switch_value(ENABLE_FEATURES_SWITCH), expected);
    }

    #[test]
    fn read_from_command_line_block_all() {
        // A switch that indicates blocked IPH with no exceptions.
        let command_line = CommandLine::from_argv(["program", "--propagate-iph-for-testing"]);
        let mut blocked = BlockedIphFeatures::new();
        blocked.maybe_read_from_command_line(&command_line);
        // The C++ teardown expects the count to stay up after this test.
        assert!(blocked.are_any_features_blocked());
        assert!(blocked.is_feature_blocked(FEATURE1.name));
        assert!(blocked.is_feature_blocked(FEATURE2.name));
    }

    #[test]
    fn read_from_command_line_allow_one_iph() {
        let switch = format!("--{PROPAGATE_IPH_FOR_TESTING_SWITCH}={}", FEATURE1.name);
        let command_line = CommandLine::from_argv(["program", switch.as_str()]);
        let mut blocked = BlockedIphFeatures::new();
        blocked.maybe_read_from_command_line(&command_line);
        assert!(blocked.are_any_features_blocked());
        assert!(!blocked.is_feature_blocked(FEATURE1.name));
        assert!(blocked.is_feature_blocked(FEATURE2.name));
    }

    #[test]
    fn read_from_command_line_allow_two_iph() {
        let switch = format!(
            "--{PROPAGATE_IPH_FOR_TESTING_SWITCH}={},{}",
            FEATURE1.name, FEATURE2.name
        );
        let command_line = CommandLine::from_argv(["program", switch.as_str()]);
        let mut blocked = BlockedIphFeatures::new();
        blocked.maybe_read_from_command_line(&command_line);
        assert!(!blocked.is_feature_blocked(FEATURE1.name));
        assert!(!blocked.is_feature_blocked(FEATURE2.name));
        // An unrelated IPH is still blocked.
        assert!(blocked.is_feature_blocked(FEATURE3.name));
    }

    #[test]
    fn read_from_command_line_happens_once() {
        let with_switch = CommandLine::from_argv(["program", "--propagate-iph-for-testing"]);
        let mut blocked = BlockedIphFeatures::new();
        blocked.maybe_read_from_command_line(&with_switch);
        blocked.maybe_read_from_command_line(&no_command_line());
        // The second call does nothing, so the block count is still 1.
        assert_eq!(blocked.global_block_count, 1);
    }

    #[test]
    fn split_feature_list_string_trims_and_skips_empty() {
        assert_eq!(split_feature_list_string(" a , b,,c "), vec!["a", "b", "c"]);
        assert!(split_feature_list_string(",,").is_empty());
    }
}
