// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/reentrancy_checker.{h,cc}`.
//!
//! A `ReentrancyChecker` is a lock that a `NonReentrantScope` takes for the
//! length of a scope. Entering a scope while another one is open on the same
//! checker stops the program, as the C++ LOG(FATAL) does.
//!
//! The C++ macros compile the check only when DCHECKs are on. This port
//! always checks.

use std::sync::atomic::{AtomicBool, Ordering};

/// The lock of the checker. Create one per object that must not be re-entered.
#[derive(Debug, Default)]
pub struct ReentrancyChecker {
    held: AtomicBool,
}

impl ReentrancyChecker {
    /// Creates a checker that no scope holds.
    pub fn new() -> Self {
        Self::default()
    }
}

/// Holds a `ReentrancyChecker` for the length of its scope.
///
/// # Panics
///
/// `new` panics if the checker is already held, as LOG(FATAL) does in C++.
#[derive(Debug)]
#[must_use = "the scope ends when the value is dropped"]
pub struct NonReentrantScope<'a> {
    checker: &'a ReentrancyChecker,
    is_lock_holder: bool,
}

impl<'a> NonReentrantScope<'a> {
    /// Enters the scope of `checker`.
    pub fn new(checker: &'a ReentrancyChecker) -> Self {
        let is_lock_holder = checker
            .held
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_ok();
        assert!(is_lock_holder, "Non-reentrant scope was reentered");
        Self {
            checker,
            is_lock_holder,
        }
    }
}

impl Drop for NonReentrantScope<'_> {
    fn drop(&mut self) {
        if !self.is_lock_holder {
            return;
        }
        debug_assert!(self.checker.held.load(Ordering::Relaxed));
        self.checker.held.store(false, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use std::panic::{catch_unwind, AssertUnwindSafe};

    use super::*;

    /// The C++ `UseNonReentrantScope` method.
    fn use_non_reentrant_scope(checker: &ReentrancyChecker) {
        let _scope = NonReentrantScope::new(checker);
    }

    #[test]
    fn construct() {
        let _checker = ReentrancyChecker::new();
    }

    #[test]
    fn non_reentrant_use() {
        let checker = ReentrancyChecker::new();
        let _scope = NonReentrantScope::new(&checker);
    }

    #[test]
    fn reentrant_use() {
        let checker = ReentrancyChecker::new();
        let _scope = NonReentrantScope::new(&checker);
        // EXPECT_DEATH_IF_SUPPORTED: the nested scope stops the program. Here
        // the panic is caught and its message is checked.
        let result = catch_unwind(AssertUnwindSafe(|| use_non_reentrant_scope(&checker)));
        let payload = result.expect_err("the nested scope must stop");
        let message = payload
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
            .unwrap_or("");
        assert!(message.contains("reentered"), "message: {message}");
    }

    #[test]
    fn scope_is_released() {
        let checker = ReentrancyChecker::new();
        {
            let _scope = NonReentrantScope::new(&checker);
        }
        use_non_reentrant_scope(&checker);
    }
}
