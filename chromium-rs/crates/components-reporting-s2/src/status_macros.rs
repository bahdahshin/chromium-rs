// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/util/status_macros.h` and `status_macros.cc`.
//!
//! `RETURN_IF_ERROR_STATUS` is [`return_if_error_status!`]. `CHECK_OK`,
//! `DCHECK_OK`, `ASSERT_OK` and `EXPECT_OK` are [`check_ok!`],
//! [`dcheck_ok!`], [`assert_ok!`] and [`expect_ok!`]. See the crate
//! documentation for how the last one differs from the C++.

use components_reporting_s1::status::Status;
use components_skills_s1::statusor::{ErrorStatus, StatusOr};

/// `base::unexpected<E>`: marks a value as the error of a [`StatusOr`].
///
/// The error may be an OK status, as in C++. Such a value does not make
/// [`return_if_error_status!`] return.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unexpected<E>(pub E);

impl<E> Unexpected<E> {
    /// `base::unexpected<E>::error()`.
    pub fn error(&self) -> &E {
        &self.0
    }

    /// Returns the error.
    pub fn into_error(self) -> E {
        self.0
    }
}

/// `ReportingStatus` (the `Status` and `base::unexpected<Status>` of
/// `status_macros.h`) as a return value of `RETURN_IF_ERROR_STATUS`.
impl<T> From<Unexpected<Status>> for StatusOr<T> {
    /// # Panics
    ///
    /// If the status is OK. The macro only converts a status that is not OK.
    fn from(value: Unexpected<Status>) -> Self {
        Err(ErrorStatus::from(value.0))
    }
}

/// `reporting::internal::ShouldReturnStatus`: whether a value is an error
/// that the macro must return, and if so the value to return.
pub mod internal {
    use super::Unexpected;
    use components_reporting_s1::status::Status;

    /// The overloads of `ShouldReturnStatus`. Only [`Status`] and
    /// [`Unexpected<Status>`] implement it, so any other type fails to
    /// compile, as the `static_assert` of the C++ does.
    pub trait ShouldReturnStatus {
        /// The value that the macro returns.
        type Value;

        /// `nullopt` if the status is OK; otherwise the value to return.
        fn should_return_status(self) -> Option<Self::Value>;
    }

    impl ShouldReturnStatus for Status {
        type Value = Status;

        fn should_return_status(self) -> Option<Status> {
            if self.ok() {
                None
            } else {
                Some(self)
            }
        }
    }

    impl ShouldReturnStatus for &Status {
        type Value = Status;

        fn should_return_status(self) -> Option<Status> {
            if self.ok() {
                None
            } else {
                Some(self.clone())
            }
        }
    }

    impl ShouldReturnStatus for Unexpected<Status> {
        type Value = Unexpected<Status>;

        fn should_return_status(self) -> Option<Unexpected<Status>> {
            if self.0.ok() {
                None
            } else {
                Some(self)
            }
        }
    }

    impl ShouldReturnStatus for &Unexpected<Status> {
        type Value = Unexpected<Status>;

        fn should_return_status(self) -> Option<Unexpected<Status>> {
            if self.0.ok() {
                None
            } else {
                Some(self.clone())
            }
        }
    }

    /// Calls [`ShouldReturnStatus::should_return_status`]. Used by the
    /// macro.
    pub fn should_return_status<T: ShouldReturnStatus>(value: T) -> Option<T::Value> {
        value.should_return_status()
    }

    /// Helper of the `*_OK` macros: whether a `Status` or a `StatusOr` is OK.
    pub trait StatusOk {
        /// `IsOK`.
        fn is_ok_status(&self) -> bool;

        /// The text of the status, for a failure message.
        fn status_text(&self) -> String;
    }

    impl StatusOk for Status {
        fn is_ok_status(&self) -> bool {
            self.ok()
        }

        fn status_text(&self) -> String {
            self.to_string()
        }
    }

    impl<T> StatusOk for Result<T, ErrorStatus> {
        fn is_ok_status(&self) -> bool {
            self.is_ok()
        }

        fn status_text(&self) -> String {
            match self {
                Ok(_) => "OK".to_string(),
                Err(status) => status.to_string(),
            }
        }
    }

    use components_skills_s1::statusor::ErrorStatus;

    /// `internal::IsOK`.
    pub fn is_ok<T: StatusOk + ?Sized>(value: &T) -> bool {
        value.is_ok_status()
    }
}

/// `RETURN_IF_ERROR_STATUS(expr)`: returns the status of `expr` from the
/// enclosing function if it is not OK. The function returns a [`Status`] or
/// a [`StatusOr`]; for a `StatusOr`, `expr` may be an [`Unexpected<Status>`].
#[macro_export]
macro_rules! return_if_error_status {
    ($expr:expr $(,)?) => {
        if let ::std::option::Option::Some(status) =
            $crate::status_macros::internal::should_return_status($expr)
        {
            return ::std::convert::Into::into(status);
        }
    };
}

/// `CHECK_OK(value)`: panics, with the status in the message, if `value`
/// is not OK. Any further arguments are the message, as with `CHECK(...) <<`.
#[macro_export]
macro_rules! check_ok {
    ($value:expr $(,)?) => {
        ::std::assert!(
            $crate::status_macros::internal::is_ok(&$value),
            "Check failed: IsOK({}) {}",
            ::std::stringify!($value),
            $crate::status_macros::internal::StatusOk::status_text(&$value)
        )
    };
    ($value:expr, $($arg:tt)+) => {
        ::std::assert!(
            $crate::status_macros::internal::is_ok(&$value),
            "{}",
            ::std::format_args!($($arg)+)
        )
    };
}

/// `DCHECK_OK(value)`: as [`check_ok!`], but checked only in debug builds.
#[macro_export]
macro_rules! dcheck_ok {
    ($($arg:tt)*) => {
        if ::std::cfg!(debug_assertions) {
            $crate::check_ok!($($arg)*);
        }
    };
}

/// `ASSERT_OK(value)`: fails the test if `value` is not OK. In Rust this is
/// the same as [`check_ok!`].
#[macro_export]
macro_rules! assert_ok {
    ($($arg:tt)*) => {
        $crate::check_ok!($($arg)*)
    };
}

/// `EXPECT_OK(value)`: fails if `value` is not OK. Rust has no non-fatal
/// assertion, so this is the same as [`assert_ok!`].
#[macro_export]
macro_rules! expect_ok {
    ($($arg:tt)*) => {
        $crate::check_ok!($($arg)*)
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status_test_function(fail: bool) -> Status {
        if fail {
            return Status::new(
                components_reporting_s1::status::error::INVALID_ARGUMENT,
                "Fail was true.",
            );
        }
        Status::status_ok().clone()
    }

    fn return_if_error_status_wrapper_function(fail: bool) -> Status {
        crate::return_if_error_status!(status_test_function(fail));
        // Return error here to make sure that we aren't just returning the OK from
        // StatusTestFunction.
        Status::new(
            components_reporting_s1::status::error::INTERNAL,
            "Returning Internal Error",
        )
    }

    #[test]
    fn returns_on_error_status() {
        let test_status = return_if_error_status_wrapper_function(true);
        assert!(!test_status.ok());
        assert_eq!(
            test_status.code(),
            components_reporting_s1::status::error::INVALID_ARGUMENT
        );
    }

    #[test]
    fn return_if_error_status_continues_on_ok() {
        let test_status = return_if_error_status_wrapper_function(false);
        assert!(!test_status.ok());
        assert_eq!(
            test_status.code(),
            components_reporting_s1::status::error::INTERNAL
        );
    }

    fn unexpected_status_test_function(fail: bool) -> Unexpected<Status> {
        if fail {
            return Unexpected(Status::new(
                components_reporting_s1::status::error::INVALID_ARGUMENT,
                "Fail was true.",
            ));
        }
        Unexpected(Status::status_ok().clone())
    }

    fn return_if_error_unexpected_status_wrapper_function(fail: bool) -> StatusOr<i32> {
        crate::return_if_error_status!(unexpected_status_test_function(fail));
        // Return error here to make sure that we aren't just returning the OK from
        // UnexpectedStatusTestFunction.
        Err(ErrorStatus::new(Status::new(
            components_reporting_s1::status::error::INTERNAL,
            "Returning Internal Error",
        )))
    }

    #[test]
    fn returns_on_error_unexpected_status() {
        let test_status = return_if_error_unexpected_status_wrapper_function(true);
        assert!(test_status.is_err());
        assert_eq!(
            test_status.unwrap_err().code(),
            components_reporting_s1::status::error::INVALID_ARGUMENT
        );
    }

    #[test]
    fn return_if_error_unexpected_status_continues_on_ok() {
        let test_status = return_if_error_unexpected_status_wrapper_function(false);
        assert!(test_status.is_err());
        assert_eq!(
            test_status.unwrap_err().code(),
            components_reporting_s1::status::error::INTERNAL
        );
    }

    #[test]
    fn check_ok_on_status() {
        let ok_status = Status::status_ok().clone();
        check_ok!(ok_status);
        check_ok!(ok_status, "error message");
        // rvalue
        check_ok!(Status::status_ok().clone());
        // Can't check on error status here because CHECK does not use gtest
        // utilities.
    }

    #[test]
    fn dcheck_ok_on_status() {
        let ok_status = Status::status_ok().clone();
        dcheck_ok!(ok_status);
        dcheck_ok!(ok_status, "error message");
        // rvalue
        dcheck_ok!(Status::status_ok().clone());
    }

    fn assert_ok_error_status() {
        assert_ok!(Status::new(
            components_reporting_s1::status::error::INTERNAL,
            ""
        ));
    }

    /// The panic message of a failed check.
    fn panic_message(f: impl FnOnce() + std::panic::UnwindSafe) -> String {
        let payload = std::panic::catch_unwind(f).err();
        let Some(payload) = payload else {
            return String::new();
        };
        payload
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_default()
    }

    #[test]
    fn assert_ok_on_status() {
        let ok_status = Status::status_ok().clone();
        assert_ok!(ok_status);
        assert_ok!(ok_status, "error message");
        // rvalue
        assert_ok!(Status::status_ok().clone());
        let message = panic_message(assert_ok_error_status);
        assert!(message.contains("INTERNAL"), "{message}");
    }

    fn expect_ok_error_status() {
        expect_ok!(Status::new(
            components_reporting_s1::status::error::INTERNAL,
            ""
        ));
    }

    #[test]
    fn expect_ok_on_status() {
        let ok_status = Status::status_ok().clone();
        expect_ok!(ok_status);
        expect_ok!(ok_status, "error message");
        // rvalue
        expect_ok!(Status::status_ok().clone());
        let message = panic_message(expect_ok_error_status);
        assert!(message.contains("INTERNAL"), "{message}");
    }

    #[test]
    fn check_ok_on_status_or() {
        let status_or: StatusOr<i32> = Ok(2);
        check_ok!(status_or);
        check_ok!(status_or, "error message");
        // rvalue
        check_ok!(StatusOr::<i32>::Ok(2));
        // Can't check on error status here because CHECK does not use gtest
        // utilities.
    }

    #[test]
    fn dcheck_ok_on_status_or() {
        let status_or: StatusOr<i32> = Ok(2);
        dcheck_ok!(status_or);
        dcheck_ok!(status_or, "error message");
        // rvalue
        dcheck_ok!(StatusOr::<i32>::Ok(2));
    }

    fn assert_ok_error_status_or() {
        let value: StatusOr<i32> = Err(ErrorStatus::new(Status::new(
            components_reporting_s1::status::error::INTERNAL,
            "",
        )));
        assert_ok!(value);
    }

    #[test]
    fn assert_ok_on_status_or() {
        let status_or: StatusOr<i32> = Ok(2);
        assert_ok!(status_or);
        assert_ok!(status_or, "error message");
        // rvalue
        assert_ok!(StatusOr::<i32>::Ok(2));
        let message = panic_message(assert_ok_error_status_or);
        assert!(message.contains("INTERNAL"), "{message}");
    }

    fn expect_ok_error_status_or() {
        let value: StatusOr<i32> = Err(ErrorStatus::new(Status::new(
            components_reporting_s1::status::error::INTERNAL,
            "",
        )));
        expect_ok!(value);
    }

    #[test]
    fn expect_ok_on_status_or() {
        let status_or: StatusOr<i32> = Ok(2);
        expect_ok!(status_or);
        expect_ok!(status_or, "error message");
        // rvalue
        expect_ok!(StatusOr::<i32>::Ok(2));
        let message = panic_message(expect_ok_error_status_or);
        assert!(message.contains("INTERNAL"), "{message}");
    }
}
