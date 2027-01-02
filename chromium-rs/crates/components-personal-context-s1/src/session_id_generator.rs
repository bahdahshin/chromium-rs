// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sessions/core/session_id_generator.{h,cc}`.
//!
//! The C++ singleton is one instance per process. Here it is one instance per
//! thread, which is reached through [`SessionIdGenerator::with_instance`]: the
//! C++ code runs it on one sequence, so each thread of this port has its own.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::token::{Random, SystemRandom};
use components_feature_engagement_s1::session_id::{IdType, SessionID};
use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;

use crate::personal_context_fetcher::histograms;

/// `kLastValuePref`.
const LAST_VALUE_PREF: &str = "session_id_generator_last_value";
/// `kCautionaryIdPadding`: the IDs jump by this much on `init`, so that IDs
/// that were given out but not saved are not given out again.
const CAUTIONARY_ID_PADDING: IdType = 50;
/// `RandomGenerator`: returns an ID in the range of the ID type.
pub type RandomGenerator = Box<dyn Fn() -> IdType>;

thread_local! {
    static INSTANCE: RefCell<SessionIdGenerator> = RefCell::new(SessionIdGenerator::new());
}

/// `DefaultRandGenerator`: `base::RandGenerator(max)`, a number in `[0, max)`.
fn default_rand_generator() -> IdType {
    let range = IdType::MAX as u64;
    let random = SystemRandom;
    // Numbers past the last full range would make the first ones likelier.
    let limit = u64::MAX - u64::MAX % range;
    let mut number = random.next_u64();
    while number >= limit {
        number = random.next_u64();
    }
    (number % range) as IdType
}

/// `SessionIdGenerator`: hands out session IDs that are unique across restarts.
pub struct SessionIdGenerator {
    local_state: Option<Rc<PrefService>>,
    last_value: IdType,
    rand_generator: RandomGenerator,
}

impl SessionIdGenerator {
    fn new() -> Self {
        Self {
            local_state: None,
            last_value: 0,
            rand_generator: Box::new(default_rand_generator),
        }
    }

    /// `GetInstance()`: runs `f` with the generator of this thread. `f` must not
    /// call `with_instance` again.
    pub fn with_instance<R>(f: impl FnOnce(&mut SessionIdGenerator) -> R) -> R {
        INSTANCE.with(|generator| f(&mut generator.borrow_mut()))
    }

    /// `RegisterPrefs`.
    pub fn register_prefs(prefs: &PrefRegistrySimple) {
        prefs.register_int64_pref(LAST_VALUE_PREF, 0, NO_REGISTRATION_FLAGS);
    }

    /// `Init`. Must be called exactly once, before `new_unique`. `local_state`
    /// stays in use until `shutdown`.
    pub fn init(&mut self, local_state: Rc<PrefService>) {
        debug_assert!(self.local_state.is_none());
        debug_assert_eq!(self.last_value, 0, "NewUnique() used before Init()");
        // The stored value is an int64, and the C++ code narrows it to an int32
        // the same way.
        self.last_value = local_state.get_int64(LAST_VALUE_PREF) as IdType;
        self.local_state = Some(local_state);
        if self.last_value <= 0 {
            self.last_value = (self.rand_generator)();
        }
        // Increment by a constant to mitigate issues during ungraceful shutdown,
        // where prefs might not have managed to persist the latest generated
        // session IDs, but other databases (e.g. sync) might have stored those
        // IDs.
        self.increment_value_by(CAUTIONARY_ID_PADDING);
    }

    /// `Shutdown`.
    pub fn shutdown(&mut self) {
        self.local_state = None;
        self.last_value = 0;
    }

    /// `NewUnique`: an ID that has not been used before, also across restarts.
    /// Must be preceded by `init`.
    pub fn new_unique(&mut self) -> SessionID {
        self.increment_value_by(1);
        debug_assert!(SessionID::is_valid_value(self.last_value));
        SessionID::from_serialized_value(self.last_value)
    }

    /// `SetHighestRestoredID`: makes sure that the next ID is not one of the
    /// restored IDs.
    pub fn set_highest_restored_id(&mut self, highest_restored_id: SessionID) {
        let mut difference: IdType = 0;
        let highest = highest_restored_id.id();
        if self.last_value < highest && highest - self.last_value < IdType::MAX / 2 {
            // Only do the check if the two numbers are not too far apart, to
            // prevent issues when `last_value` loops back to 0.
            difference = highest - self.last_value;
            self.increment_value_by(difference);
        }
        histograms().record("Session.ID.RestoredDifference", i64::from(difference));
    }

    /// `GetLastValuePrefNameForTest`.
    pub fn get_last_value_pref_name_for_test() -> &'static str {
        LAST_VALUE_PREF
    }

    /// `SetRandomGeneratorForTest`.
    pub fn set_random_generator_for_test(&mut self, rand_generator: RandomGenerator) {
        self.rand_generator = rand_generator;
    }

    /// `IsInitializedForTest`.
    pub fn is_initialized_for_test(&self) -> bool {
        self.local_state.is_some()
    }

    /// `IncrementValueBy`. The value goes back to 0 when it would overflow, and
    /// the new value is saved when there are prefs.
    fn increment_value_by(&mut self, increment: IdType) {
        debug_assert!(0 < increment);
        debug_assert!(0 <= self.last_value);
        if self.last_value > IdType::MAX - increment {
            self.last_value = 0;
        }
        self.last_value += increment;
        if let Some(local_state) = &self.local_state {
            local_state.set_int64(LAST_VALUE_PREF, i64::from(self.last_value));
        }
    }
}
