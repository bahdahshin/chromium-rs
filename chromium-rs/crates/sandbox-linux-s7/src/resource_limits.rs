// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/services/resource_limits.h` and `.cc`: lowering and
//! adjusting the limits of a process (`getrlimit` and `setrlimit`).
//!
//! Safe Rust without `libc` has no `getrlimit` or `setrlimit`, so the two
//! system calls are the trait [`Rlimit`], which the caller supplies. The
//! functions return `0` on success and the `errno` of the failed call, as the
//! C++ does.

use std::cmp::min;

/// `struct rlimit`, with `rlim_t` as `u64`, which is the type on Linux.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RLimit {
    /// `rlim_cur`: the soft limit.
    pub rlim_cur: u64,
    /// `rlim_max`: the hard limit.
    pub rlim_max: u64,
}

/// The two system calls of the resource limits. An `Err` holds the `errno`
/// of the failed call.
pub trait Rlimit {
    /// `getrlimit(resource, ...)`.
    fn getrlimit(&self, resource: i32) -> Result<RLimit, i32>;
    /// `setrlimit(resource, &limit)`.
    fn setrlimit(&self, resource: i32, limit: RLimit) -> Result<(), i32>;
}

/// Lowers the soft and hard limit of `resource` to `limit`. If the current
/// limit is lower than `limit`, it is kept. Returns 0 on success, or the
/// `errno` of the failed call (`ResourceLimits::Lower`).
pub fn lower<S: Rlimit + ?Sized>(sys: &S, resource: i32, limit: u64) -> i32 {
    lower_soft_and_hard_limits(sys, resource, limit, limit)
}

/// Lowers the soft limit of `resource` to `soft_limit` and the hard limit to
/// `hard_limit`. If the current limit is lower than the new value, it is kept.
/// Returns 0 on success, or the `errno` of the failed call
/// (`ResourceLimits::LowerSoftAndHardLimits`).
pub fn lower_soft_and_hard_limits<S: Rlimit + ?Sized>(
    sys: &S,
    resource: i32,
    soft_limit: u64,
    hard_limit: u64,
) -> i32 {
    let old_rlimit = match sys.getrlimit(resource) {
        Ok(old) => old,
        Err(errno) => return errno,
    };
    // Make sure that the existing limit is not raised.
    let new_rlimit = RLimit {
        rlim_cur: min(old_rlimit.rlim_cur, soft_limit),
        rlim_max: min(old_rlimit.rlim_max, hard_limit),
    };
    match sys.setrlimit(resource, new_rlimit) {
        Ok(()) => 0,
        Err(errno) => errno,
    }
}

/// Changes the soft limit of `resource` to the current soft limit plus
/// `change`. If that is larger than the hard limit, the soft limit becomes the
/// hard limit. If the sum does not fit in the limit type, or is negative, the
/// soft limit becomes the hard limit too. Returns 0 on success, or the `errno`
/// of the failed call (`ResourceLimits::AdjustCurrent`).
pub fn adjust_current<S: Rlimit + ?Sized>(sys: &S, resource: i32, change: i64) -> i32 {
    let old_rlimit = match sys.getrlimit(resource) {
        Ok(old) => old,
        Err(errno) => return errno,
    };
    // The sum is computed exactly, as `CheckedNumeric` does, and then checked
    // to fit in `rlim_t`. An invalid sum gives the default, the hard limit.
    let sum = i128::from(old_rlimit.rlim_cur) + i128::from(change);
    let new_limit = match u64::try_from(sum) {
        Ok(value) => value,
        Err(_) => old_rlimit.rlim_max,
    };
    let new_rlimit = RLimit {
        rlim_cur: min(new_limit, old_rlimit.rlim_max),
        rlim_max: old_rlimit.rlim_max,
    };
    // `setrlimit` fails if the soft limit is larger than the hard limit.
    match sys.setrlimit(resource, new_rlimit) {
        Ok(()) => 0,
        Err(errno) => errno,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;

    /// A fake of the system calls. It keeps one limit per resource, and it
    /// fails like the kernel does when the soft limit is above the hard limit.
    #[derive(Default)]
    struct FakeRlimit {
        limits: RefCell<HashMap<i32, RLimit>>,
        getrlimit_errno: Cell<Option<i32>>,
        setrlimit_errno: Cell<Option<i32>>,
        last_set: Cell<Option<(i32, RLimit)>>,
    }

    impl FakeRlimit {
        fn with(resource: i32, rlim_cur: u64, rlim_max: u64) -> Self {
            let fake = FakeRlimit::default();
            fake.limits
                .borrow_mut()
                .insert(resource, RLimit { rlim_cur, rlim_max });
            fake
        }

        fn current(&self, resource: i32) -> RLimit {
            self.limits.borrow()[&resource]
        }
    }

    impl Rlimit for FakeRlimit {
        fn getrlimit(&self, resource: i32) -> Result<RLimit, i32> {
            if let Some(errno) = self.getrlimit_errno.get() {
                return Err(errno);
            }
            match self.limits.borrow().get(&resource) {
                Some(limit) => Ok(*limit),
                None => Err(22),
            }
        }

        fn setrlimit(&self, resource: i32, limit: RLimit) -> Result<(), i32> {
            self.last_set.set(Some((resource, limit)));
            if let Some(errno) = self.setrlimit_errno.get() {
                return Err(errno);
            }
            if limit.rlim_cur > limit.rlim_max {
                return Err(22);
            }
            self.limits.borrow_mut().insert(resource, limit);
            Ok(())
        }
    }

    const NPROC: i32 = 6;

    #[test]
    fn lower_sets_both_limits_to_the_smaller_value() {
        let fake = FakeRlimit::with(NPROC, 100, 200);
        assert_eq!(lower(&fake, NPROC, 0), 0);
        assert_eq!(
            fake.current(NPROC),
            RLimit {
                rlim_cur: 0,
                rlim_max: 0
            }
        );
    }

    #[test]
    fn lower_keeps_a_limit_that_is_already_lower() {
        let fake = FakeRlimit::with(NPROC, 10, 300);
        assert_eq!(lower(&fake, NPROC, 50), 0);
        assert_eq!(
            fake.current(NPROC),
            RLimit {
                rlim_cur: 10,
                rlim_max: 50
            }
        );
    }

    #[test]
    fn lower_soft_and_hard_limits_sets_each_limit() {
        let fake = FakeRlimit::with(NPROC, 100, 200);
        assert_eq!(lower_soft_and_hard_limits(&fake, NPROC, 20, 30), 0);
        assert_eq!(
            fake.current(NPROC),
            RLimit {
                rlim_cur: 20,
                rlim_max: 30
            }
        );
    }

    #[test]
    fn lower_soft_and_hard_limits_does_not_raise_limits() {
        let fake = FakeRlimit::with(NPROC, 5, 7);
        assert_eq!(lower_soft_and_hard_limits(&fake, NPROC, 20, 30), 0);
        assert_eq!(
            fake.current(NPROC),
            RLimit {
                rlim_cur: 5,
                rlim_max: 7
            }
        );
    }

    #[test]
    fn lower_returns_the_errno_of_getrlimit() {
        let fake = FakeRlimit::with(NPROC, 100, 200);
        fake.getrlimit_errno.set(Some(13));
        assert_eq!(lower(&fake, NPROC, 0), 13);
        assert_eq!(fake.last_set.get(), None);
    }

    #[test]
    fn lower_returns_the_errno_of_setrlimit() {
        let fake = FakeRlimit::with(NPROC, 100, 200);
        fake.setrlimit_errno.set(Some(1));
        assert_eq!(lower(&fake, NPROC, 0), 1);
    }

    #[test]
    fn adjust_current_adds_the_change() {
        let fake = FakeRlimit::with(NPROC, 100, 200);
        assert_eq!(adjust_current(&fake, NPROC, 50), 0);
        assert_eq!(
            fake.current(NPROC),
            RLimit {
                rlim_cur: 150,
                rlim_max: 200
            }
        );
    }

    #[test]
    fn adjust_current_caps_the_soft_limit_at_the_hard_limit() {
        let fake = FakeRlimit::with(NPROC, 100, 200);
        assert_eq!(adjust_current(&fake, NPROC, 500), 0);
        assert_eq!(
            fake.current(NPROC),
            RLimit {
                rlim_cur: 200,
                rlim_max: 200
            }
        );
    }

    #[test]
    fn adjust_current_uses_the_hard_limit_when_the_sum_is_negative() {
        let fake = FakeRlimit::with(NPROC, 100, 200);
        assert_eq!(adjust_current(&fake, NPROC, -500), 0);
        assert_eq!(
            fake.current(NPROC),
            RLimit {
                rlim_cur: 200,
                rlim_max: 200
            }
        );
    }

    #[test]
    fn adjust_current_uses_the_hard_limit_when_the_sum_overflows() {
        let fake = FakeRlimit::with(NPROC, u64::MAX, 200);
        assert_eq!(adjust_current(&fake, NPROC, 1), 0);
        assert_eq!(
            fake.current(NPROC),
            RLimit {
                rlim_cur: 200,
                rlim_max: 200
            }
        );
    }

    #[test]
    fn adjust_current_can_lower_the_soft_limit() {
        let fake = FakeRlimit::with(NPROC, 100, 200);
        assert_eq!(adjust_current(&fake, NPROC, -30), 0);
        assert_eq!(
            fake.current(NPROC),
            RLimit {
                rlim_cur: 70,
                rlim_max: 200
            }
        );
    }

    #[test]
    fn adjust_current_returns_the_errno_of_getrlimit() {
        let fake = FakeRlimit::with(NPROC, 100, 200);
        fake.getrlimit_errno.set(Some(3));
        assert_eq!(adjust_current(&fake, NPROC, 1), 3);
    }

    #[test]
    fn adjust_current_returns_the_errno_of_setrlimit() {
        let fake = FakeRlimit::with(NPROC, 100, 200);
        fake.setrlimit_errno.set(Some(4));
        assert_eq!(adjust_current(&fake, NPROC, 1), 4);
    }
}
