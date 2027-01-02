// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/util/statusor.h` and `statusor.cc`.
//!
//! `StatusOr<T>` is `base::expected<T, internal::ErrorStatus>`, which is a
//! `Result<T, ErrorStatus>` here. An [`ErrorStatus`] is a [`Status`] that is
//! not OK.

use std::ops::Deref;

use components_reporting_s1::status::{error, Status};

/// `internal::ErrorStatus`: a [`Status`] that is not OK.
#[must_use]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErrorStatus(Status);

impl ErrorStatus {
    /// Wraps `status`.
    ///
    /// # Panics
    ///
    /// If `status` is OK. The C++ constructor has `CHECK(!ok())`.
    pub fn new(status: Status) -> Self {
        assert!(!status.ok(), "The status must not be OK");
        Self(status)
    }

    /// Returns the wrapped status.
    pub fn into_status(self) -> Status {
        self.0
    }
}

impl Deref for ErrorStatus {
    type Target = Status;

    fn deref(&self) -> &Status {
        &self.0
    }
}

impl From<Status> for ErrorStatus {
    /// # Panics
    ///
    /// If `status` is OK.
    fn from(status: Status) -> Self {
        Self::new(status)
    }
}

/// `reporting::StatusOr<T>`: a value, or an [`ErrorStatus`].
pub type StatusOr<T> = Result<T, ErrorStatus>;

/// `reporting::CreateUnknownErrorStatusOr`: the `base::unexpected<Status>`
/// that says the value was never initialized. The C++ keeps one static copy;
/// a new copy is returned here, with the same code and message.
pub fn create_unknown_error_status_or() -> Status {
    Status::new(error::UNKNOWN, "Not initialized")
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use components_reporting_s1::status::Scoped;

    use super::*;

    #[test]
    fn move_construct_from_and_extract_to_status_implicitly() {
        let status = Status::new(error::INTERNAL, "internal error");
        let status_or: StatusOr<i32> = Err(ErrorStatus::new(status.clone()));
        let extracted_status = error_of(status_or).into_status();
        assert_eq!(status, extracted_status);
    }

    #[test]
    fn copy_construct_from_and_extract_to_status_implicitly() {
        let status = Status::new(error::INTERNAL, "internal error");
        let unexpected_status = ErrorStatus::new(status.clone());
        let status_or: StatusOr<i32> = Err(unexpected_status.clone());
        let extracted_status = error_of(status_or).into_status();
        assert_eq!(status, extracted_status);
        assert_eq!(unexpected_status.into_status(), status);
    }

    /// The error of a `StatusOr` that must be an error.
    fn error_of<T: std::fmt::Debug>(result: StatusOr<T>) -> ErrorStatus {
        match result {
            Err(error) => error,
            Ok(value) => panic!("expected an error, got {value:?}"),
        }
    }

    struct Handler;

    impl Handler {
        fn handle(&self, done_cb: Scoped<StatusOr<i64>>) {
            done_cb.run(Ok(12345));
        }
    }

    #[test]
    fn callback_after_deletion() {
        let handler = Rc::new(Handler);
        let weak_handler = Rc::downgrade(&handler);

        // The callback that runs while the handler is alive.
        let alive_result: Rc<RefCell<Option<StatusOr<i64>>>> = Rc::new(RefCell::new(None));
        let alive_sink = Rc::clone(&alive_result);
        let alive_done = Scoped::new(
            Box::new(move |result| *alive_sink.borrow_mut() = Some(result)),
            Err(ErrorStatus::new(Status::new(
                error::UNAVAILABLE,
                "Handler destructed",
            ))),
        );
        let alive_weak = weak_handler.clone();
        let alive_task: Box<dyn FnOnce()> = Box::new(move || {
            if let Some(handler) = alive_weak.upgrade() {
                handler.handle(alive_done);
            }
        });
        alive_task();
        let result = alive_result.borrow_mut().take();
        let result = result.expect("the callback ran");
        assert!(result.is_ok(), "{:?}", result);
        assert_eq!(result.ok(), Some(12345));

        // The callback that is run after the handler has been deleted.
        let dead_result: Rc<RefCell<Option<StatusOr<i64>>>> = Rc::new(RefCell::new(None));
        let dead_sink = Rc::clone(&dead_result);
        let dead_done = Scoped::new(
            Box::new(move |result| *dead_sink.borrow_mut() = Some(result)),
            Err(ErrorStatus::new(Status::new(
                error::UNAVAILABLE,
                "Handler destructed",
            ))),
        );
        let async_cb_dead: Box<dyn FnOnce()> = Box::new(move || {
            if let Some(handler) = weak_handler.upgrade() {
                handler.handle(dead_done);
            }
            // If the handler is gone, `dead_done` is dropped here, and it runs
            // its failure callback.
        });
        drop(handler);
        async_cb_dead();

        let result = dead_result.borrow_mut().take();
        let result = result.expect("the failure callback ran");
        let error = result.expect_err("the callback got an error");
        assert_eq!(error::UNAVAILABLE, error.code());
        assert_eq!("Handler destructed", error.error_message());
    }
}
