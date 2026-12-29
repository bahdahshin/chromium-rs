// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/early_metrics_guard.{h,cc}`.
//!
//! The C++ keeps the active guard in a process-wide pointer. Here that state
//! is per thread: a guard is not `Send`, so it is always dropped on the thread
//! that made it.

use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;

use chromium_proto::third_party::metrics_proto::system_profile::SystemProfileProto;
use components_prefs_s2::pref_service::PrefService;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;

use crate::environment_recorder::EnvironmentRecorder;

/// The state of the active guard of this thread.
struct ActiveGuard {
    /// The preferences of the previous session. `None` means that there is no
    /// local state, so there is no cached profile.
    local_state: Option<Rc<PrefService>>,
    /// Computes the SHA-1 of the saved profile.
    primitives: Rc<dyn ObsoletePrimitives>,
    /// Whether the cache has been loaded. It is loaded at most once per guard.
    cache_loaded: bool,
    /// The profile of the previous session, if it could be loaded.
    cached_system_profile: Option<SystemProfileProto>,
}

thread_local! {
    /// `g_active_guard`.
    static ACTIVE_GUARD: RefCell<Option<ActiveGuard>> = const { RefCell::new(None) };
}

/// `metrics::EarlyMetricsGuard`: while it exists, early metrics recording is
/// active, and the system profile of the previous session can be read.
///
/// Only one guard may exist on a thread at a time.
pub struct EarlyMetricsGuard {
    /// Keeps the guard on the thread that made it, as an `Rc` is not `Send`.
    _not_send: PhantomData<Rc<()>>,
}

impl EarlyMetricsGuard {
    /// Makes a guard that reads the previous session's profile from
    /// `local_state`, which may be `None`.
    ///
    /// # Panics
    ///
    /// Panics if another guard is active on this thread, as the C++ `CHECK`
    /// does.
    pub fn new(
        local_state: Option<Rc<PrefService>>,
        primitives: Rc<dyn ObsoletePrimitives>,
    ) -> Self {
        ACTIVE_GUARD.with(|active| {
            let mut active = active.borrow_mut();
            assert!(active.is_none(), "CHECK(!g_active_guard) failed");
            *active = Some(ActiveGuard {
                local_state,
                primitives,
                cache_loaded: false,
                cached_system_profile: None,
            });
        });
        Self {
            _not_send: PhantomData,
        }
    }

    /// Whether a guard is active on this thread.
    pub fn is_early_metrics_recording_active() -> bool {
        ACTIVE_GUARD.with(|active| active.borrow().is_some())
    }

    /// The cached system profile of the previous session. It is decoded once
    /// per guard. Returns `None` if no guard is active, if there is no local
    /// state, or if the cache cannot be loaded.
    ///
    /// The C++ returns a pointer into the guard. This returns a copy.
    pub fn get_cached_system_profile() -> Option<SystemProfileProto> {
        ACTIVE_GUARD.with(|active| {
            let mut active = active.borrow_mut();
            let guard = active.as_mut()?;
            get_or_load_cached_system_profile(guard)
        })
    }
}

/// `GetOrLoadCachedSystemProfile`.
fn get_or_load_cached_system_profile(guard: &mut ActiveGuard) -> Option<SystemProfileProto> {
    let local_state = guard.local_state.clone()?;
    if !guard.cache_loaded {
        guard.cache_loaded = true;
        let recorder = EnvironmentRecorder::new(local_state, guard.primitives.clone());
        guard.cached_system_profile = recorder.load_environment_from_prefs();
    }
    guard.cached_system_profile.clone()
}

impl Drop for EarlyMetricsGuard {
    fn drop(&mut self) {
        ACTIVE_GUARD.with(|active| {
            let mut active = active.borrow_mut();
            // CHECK_EQ(g_active_guard, this): this guard is the active one.
            assert!(active.is_some(), "CHECK_EQ(g_active_guard, this) failed");
            *active = None;
        });
    }
}

#[cfg(test)]
mod tests {
    use std::panic::{catch_unwind, AssertUnwindSafe};

    use super::*;
    use crate::test_support::ReferenceObsoletePrimitives;

    fn primitives() -> Rc<dyn ObsoletePrimitives> {
        Rc::new(ReferenceObsoletePrimitives)
    }

    #[test]
    fn flag_state() {
        assert!(!EarlyMetricsGuard::is_early_metrics_recording_active());
        {
            let _guard = EarlyMetricsGuard::new(None, primitives());
            assert!(EarlyMetricsGuard::is_early_metrics_recording_active());
        }
        assert!(!EarlyMetricsGuard::is_early_metrics_recording_active());
    }

    #[test]
    fn nested_guards_check() {
        let _guard1 = EarlyMetricsGuard::new(None, primitives());
        let result = catch_unwind(AssertUnwindSafe(|| {
            let _guard2 = EarlyMetricsGuard::new(None, primitives());
        }));
        assert!(result.is_err());
        // The first guard is still the active one.
        assert!(EarlyMetricsGuard::is_early_metrics_recording_active());
    }

    #[test]
    fn no_cached_profile_without_a_guard() {
        assert!(EarlyMetricsGuard::get_cached_system_profile().is_none());
    }

    #[test]
    fn no_cached_profile_without_local_state() {
        let _guard = EarlyMetricsGuard::new(None, primitives());
        assert!(EarlyMetricsGuard::get_cached_system_profile().is_none());
    }
}
