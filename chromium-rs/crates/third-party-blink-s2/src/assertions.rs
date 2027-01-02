// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/wtf/assertions.h`.
//!
//! The C++ macros become Rust macros. `DCHECK` is `debug_assert!`, and `CHECK`
//! is `assert!`. Rust has no `base::Location`, so `dcheck_at!` evaluates its
//! location argument and then checks the condition only.

/// Whether the security checks are on: in debug builds, as the C++ does with
/// `ADDRESS_SANITIZER` or `DCHECK_IS_ON()`.
pub const ENABLE_SECURITY_ASSERT: bool = cfg!(debug_assertions);

/// `DCHECK_AT(condition, location)`: a debug check. The location is only
/// evaluated, since Rust has no `base::Location` to print.
#[macro_export]
macro_rules! dcheck_at {
    ($condition:expr, $location:expr $(,)?) => {{
        let _ = &$location;
        debug_assert!($condition, "DCHECK failed: {}", stringify!($condition));
    }};
}

/// `SECURITY_DCHECK(condition)`: a fatal check in builds with security checks.
#[macro_export]
macro_rules! security_dcheck {
    ($condition:expr $(,)?) => {
        if $crate::assertions::ENABLE_SECURITY_ASSERT {
            assert!(
                $condition,
                "Security DCHECK failed: {}. ",
                stringify!($condition)
            );
        }
    };
}

/// `SECURITY_CHECK(condition)`: always a fatal check.
#[macro_export]
macro_rules! security_check {
    ($condition:expr $(,)?) => {{
        assert!(
            $condition,
            "Security CHECK failed: {}. ",
            stringify!($condition)
        );
    }};
}

/// `DEFINE_COMPARISON_OPERATORS_WITH_REFERENCES(Type)`: equality of a type by
/// object identity, between values and references.
#[macro_export]
macro_rules! define_comparison_operators_with_references {
    ($type:ty) => {
        impl PartialEq for $type {
            fn eq(&self, other: &Self) -> bool {
                std::ptr::eq(self, other)
            }
        }
        impl PartialEq<&$type> for $type {
            fn eq(&self, other: &&$type) -> bool {
                std::ptr::eq(self, *other)
            }
        }
        impl PartialEq<$type> for &$type {
            fn eq(&self, other: &$type) -> bool {
                std::ptr::eq(*self, other)
            }
        }
    };
}

/// `STATIC_ASSERT_ENUM(a, b)`: a compile-time check that two enum values have
/// the same number.
#[macro_export]
macro_rules! static_assert_enum {
    ($a:expr, $b:expr $(,)?) => {
        const _: () = assert!(($a as i64) == ($b as i64), "mismatching enum");
    };
}

#[cfg(test)]
mod tests {
    use std::hint::black_box;
    use std::panic::catch_unwind;

    #[test]
    fn assertions() {
        debug_assert!(black_box(true));
        if cfg!(debug_assertions) {
            assert!(catch_unwind(|| debug_assert!(black_box(false))).is_err());
            assert!(catch_unwind(|| dcheck_at!(black_box(false), "location")).is_err());
        } else {
            // Not evaluated in release builds.
            debug_assert!(black_box(false));
        }

        assert!(black_box(true));
        assert!(catch_unwind(|| assert!(black_box(false))).is_err());
        assert!(catch_unwind(|| unreachable!()).is_err());

        crate::security_dcheck!(black_box(true));
        if crate::assertions::ENABLE_SECURITY_ASSERT {
            assert!(catch_unwind(|| crate::security_dcheck!(black_box(false))).is_err());
        } else {
            crate::security_dcheck!(black_box(false));
        }

        crate::security_check!(black_box(true));
        assert!(catch_unwind(|| crate::security_check!(black_box(false))).is_err());
    }

    #[derive(Debug)]
    struct Object {
        value: i32,
    }

    crate::define_comparison_operators_with_references!(Object);

    #[test]
    fn comparison_operators_compare_identity() {
        let first = Object { value: 1 };
        let second = Object { value: 1 };
        assert!(PartialEq::eq(&first, &first));
        assert!(first != second);
        assert!(PartialEq::<&Object>::eq(&first, &&first));
        assert!(PartialEq::<Object>::eq(&&first, &first));
        assert!(!PartialEq::<&Object>::eq(&first, &&second));
        assert_eq!(first.value, second.value);
    }

    #[derive(Clone, Copy)]
    #[repr(u8)]
    enum First {
        A = 3,
    }

    #[derive(Clone, Copy)]
    #[repr(i32)]
    enum Second {
        B = 3,
    }

    crate::static_assert_enum!(First::A, Second::B);
}
