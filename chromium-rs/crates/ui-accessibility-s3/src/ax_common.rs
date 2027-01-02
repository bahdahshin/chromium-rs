// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/accessibility/ax_common.h`.
//!
//! The C++ picks between CHECK and DCHECK with build flags. Here
//! `AX_FAIL_FAST_BUILD` is `cfg!(debug_assertions)`: in a debug build the
//! `sanitizer_check*` macros are `assert!`s, and in a release build they are
//! `debug_assert!`s, which compile to nothing. Both branches are compiled, so
//! the condition is always type-checked.

/// `AX_FAIL_FAST_BUILD()`. The C++ value depends on `DCHECK_IS_ON()`,
/// `OFFICIAL_BUILD` and `USE_BLINK`. This port takes debug assertions as the
/// fail-fast setting.
pub const AX_FAIL_FAST_BUILD: bool = cfg!(debug_assertions);

/// `SanitizerNotreachedInternalAlwaysFalse`: always false. The C++ uses it as
/// a CHECK that always fails, to end the process in `SANITIZER_NOTREACHED()`.
pub fn sanitizer_notreached_internal_always_false() -> bool {
    false
}

/// `SANITIZER_CHECK(val)`.
#[macro_export]
macro_rules! sanitizer_check {
    ($val:expr $(,)?) => {
        if $crate::ax_common::AX_FAIL_FAST_BUILD {
            assert!($val)
        } else {
            debug_assert!($val)
        }
    };
}

/// `SANITIZER_CHECK_EQ(val1, val2)`.
#[macro_export]
macro_rules! sanitizer_check_eq {
    ($left:expr, $right:expr $(,)?) => {
        if $crate::ax_common::AX_FAIL_FAST_BUILD {
            assert_eq!($left, $right)
        } else {
            debug_assert_eq!($left, $right)
        }
    };
}

/// `SANITIZER_CHECK_NE(val1, val2)`.
#[macro_export]
macro_rules! sanitizer_check_ne {
    ($left:expr, $right:expr $(,)?) => {
        if $crate::ax_common::AX_FAIL_FAST_BUILD {
            assert_ne!($left, $right)
        } else {
            debug_assert_ne!($left, $right)
        }
    };
}

/// `SANITIZER_CHECK_LE(val1, val2)`.
#[macro_export]
macro_rules! sanitizer_check_le {
    ($left:expr, $right:expr $(,)?) => {
        if $crate::ax_common::AX_FAIL_FAST_BUILD {
            assert!($left <= $right)
        } else {
            debug_assert!($left <= $right)
        }
    };
}

/// `SANITIZER_CHECK_LT(val1, val2)`.
#[macro_export]
macro_rules! sanitizer_check_lt {
    ($left:expr, $right:expr $(,)?) => {
        if $crate::ax_common::AX_FAIL_FAST_BUILD {
            assert!($left < $right)
        } else {
            debug_assert!($left < $right)
        }
    };
}

/// `SANITIZER_CHECK_GE(val1, val2)`.
#[macro_export]
macro_rules! sanitizer_check_ge {
    ($left:expr, $right:expr $(,)?) => {
        if $crate::ax_common::AX_FAIL_FAST_BUILD {
            assert!($left >= $right)
        } else {
            debug_assert!($left >= $right)
        }
    };
}

/// `SANITIZER_CHECK_GT(val1, val2)`.
#[macro_export]
macro_rules! sanitizer_check_gt {
    ($left:expr, $right:expr $(,)?) => {
        if $crate::ax_common::AX_FAIL_FAST_BUILD {
            assert!($left > $right)
        } else {
            debug_assert!($left > $right)
        }
    };
}

/// `SANITIZER_NOTREACHED()`: a CHECK on `SanitizerNotreachedInternalAlwaysFalse`
/// in fail-fast builds, and `DCHECK(false)` otherwise.
#[macro_export]
macro_rules! sanitizer_notreached {
    () => {
        $crate::sanitizer_check!($crate::ax_common::sanitizer_notreached_internal_always_false())
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notreached_helper_is_false() {
        assert!(!sanitizer_notreached_internal_always_false());
    }

    #[test]
    fn check_macros_accept_true_conditions() {
        sanitizer_check!(1 < 2);
        sanitizer_check_eq!(3, 3);
        sanitizer_check_ne!(3, 4);
        sanitizer_check_le!(3, 3);
        sanitizer_check_lt!(3, 4);
        sanitizer_check_ge!(4, 4);
        sanitizer_check_gt!(5, 4);
    }
}
