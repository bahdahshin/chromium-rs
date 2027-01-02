// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/util/status.h` and `status.cc`.

use std::fmt;
use std::sync::LazyLock;

use chromium_proto::components::reporting::proto::synced::status::StatusProto;

/// `reporting::error`: the codes of `google/rpc/code.proto`.
pub mod error {
    /// `error::Code`. C++ stores any `int32_t` here, so the codes are plain
    /// integers and values outside the list are allowed.
    pub type Code = i32;

    pub const OK: Code = 0;
    pub const CANCELLED: Code = 1;
    pub const UNKNOWN: Code = 2;
    pub const INVALID_ARGUMENT: Code = 3;
    pub const DEADLINE_EXCEEDED: Code = 4;
    pub const NOT_FOUND: Code = 5;
    pub const ALREADY_EXISTS: Code = 6;
    pub const PERMISSION_DENIED: Code = 7;
    pub const RESOURCE_EXHAUSTED: Code = 8;
    pub const FAILED_PRECONDITION: Code = 9;
    pub const ABORTED: Code = 10;
    pub const OUT_OF_RANGE: Code = 11;
    pub const UNIMPLEMENTED: Code = 12;
    pub const INTERNAL: Code = 13;
    pub const UNAVAILABLE: Code = 14;
    pub const DATA_LOSS: Code = 15;
    pub const UNAUTHENTICATED: Code = 16;
    /// The value should always be kept last.
    pub const MAX_VALUE: Code = 17;

    /// `CodeEnumToString`: the name of the code, or `ILLEGAL[n]` for a value
    /// that is not in the list.
    pub(crate) fn code_enum_to_string(code: Code) -> String {
        let name = match code {
            OK => "OK",
            CANCELLED => "CANCELLED",
            UNKNOWN => "UNKNOWN",
            INVALID_ARGUMENT => "INVALID_ARGUMENT",
            DEADLINE_EXCEEDED => "DEADLINE_EXCEEDED",
            NOT_FOUND => "NOT_FOUND",
            ALREADY_EXISTS => "ALREADY_EXISTS",
            PERMISSION_DENIED => "PERMISSION_DENIED",
            RESOURCE_EXHAUSTED => "RESOURCE_EXHAUSTED",
            FAILED_PRECONDITION => "FAILED_PRECONDITION",
            ABORTED => "ABORTED",
            OUT_OF_RANGE => "OUT_OF_RANGE",
            UNIMPLEMENTED => "UNIMPLEMENTED",
            INTERNAL => "INTERNAL",
            UNAVAILABLE => "UNAVAILABLE",
            DATA_LOSS => "DATA_LOSS",
            UNAUTHENTICATED => "UNAUTHENTICATED",
            _ => return format!("ILLEGAL[{code}]"),
        };
        name.to_string()
    }
}

/// `reporting::Status`. A code in the canonical error space and a message.
/// A status with code `OK` has an empty message.
#[must_use]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    error_code: error::Code,
    error_message: String,
}

static STATUS_OK: LazyLock<Status> = LazyLock::new(Status::default);

impl Default for Status {
    /// Creates a "successful" status.
    fn default() -> Self {
        Self {
            error_code: error::OK,
            error_message: String::new(),
        }
    }
}

impl Status {
    /// Creates a status with the given code and message. If `error_code` is
    /// `OK`, the message is ignored and the result equals `Status::status_ok()`.
    pub fn new(error_code: error::Code, error_message: impl Into<String>) -> Self {
        let error_message = if error_code != error::OK {
            error_message.into()
        } else {
            String::new()
        };
        Self {
            error_code,
            error_message,
        }
    }

    /// `Status::StatusOK()`: the pre-defined successful status.
    pub fn status_ok() -> &'static Status {
        &STATUS_OK
    }

    /// `ok()`.
    pub fn ok(&self) -> bool {
        self.error_code == error::OK
    }

    /// `error_code()`.
    pub fn error_code(&self) -> i32 {
        self.error_code
    }

    /// `code()`.
    pub fn code(&self) -> error::Code {
        self.error_code
    }

    /// `error_message()`.
    pub fn error_message(&self) -> &str {
        &self.error_message
    }

    /// `message()`.
    pub fn message(&self) -> &str {
        &self.error_message
    }

    /// `SaveTo`: sets `code` in `status_proto`, and the error message unless
    /// the status is OK, in which case the message is cleared.
    pub fn save_to(&self, status_proto: &mut StatusProto) {
        status_proto.code = Some(self.error_code);
        if self.error_code != error::OK {
            status_proto.error_message = Some(self.error_message.clone());
        } else {
            status_proto.error_message = None;
        }
    }

    /// `RestoreFrom`: takes the code and, unless it is OK, the message of
    /// `status_proto`. A missing code is 0, which is OK.
    pub fn restore_from(&mut self, status_proto: &StatusProto) {
        self.error_code = status_proto.code();
        if self.error_code != error::OK {
            self.error_message = status_proto.error_message().to_string();
        } else {
            self.error_message.clear();
        }
    }
}

impl fmt::Display for Status {
    /// `ToString()` and `operator<<`: the code name, then `:` and the message
    /// if there is one. An OK status prints `OK`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.error_code == error::OK {
            return f.write_str("OK");
        }
        let mut output = error::code_enum_to_string(self.error_code);
        if !self.error_message.is_empty() {
            output.push(':');
            output.push_str(&self.error_message);
        }
        f.write_str(&output)
    }
}

/// The callback of a [`Scoped`], which receives the failed value.
type FailureCallback<Failed> = Box<dyn FnOnce(Failed)>;

/// `reporting::Scoped<Failed>`: a callback that is run with `failed` when the
/// value goes out of scope without having been run. `run` runs it with the
/// value given to it instead.
#[must_use]
pub struct Scoped<Failed = Status> {
    inner: Option<(FailureCallback<Failed>, Failed)>,
}

impl<Failed> Scoped<Failed> {
    /// Wraps `callback`, which is run with `failed` if this value is dropped.
    pub fn new(callback: FailureCallback<Failed>, failed: Failed) -> Self {
        Self {
            inner: Some((callback, failed)),
        }
    }

    /// Runs the wrapped callback with `value`. The failure value is dropped
    /// without running the callback again.
    pub fn run(mut self, value: Failed) {
        if let Some((callback, _failed)) = self.inner.take() {
            callback(value);
        }
    }
}

impl<Failed> Drop for Scoped<Failed> {
    fn drop(&mut self) {
        if let Some((callback, failed)) = self.inner.take() {
            callback(failed);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    #[test]
    fn empty() {
        let status = Status::default();
        assert_eq!(error::OK, status.error_code());
        assert_eq!(error::OK, status.code());
        assert_eq!("OK", status.to_string());
    }

    #[test]
    fn generic_codes() {
        assert_eq!(error::OK, Status::status_ok().error_code());
        assert_eq!(error::OK, Status::status_ok().code());
        assert_eq!("OK", Status::status_ok().to_string());
    }

    #[test]
    fn ok_constructor_ignores_message() {
        let status = Status::new(error::OK, "msg");
        assert!(status.ok());
        assert_eq!("OK", status.to_string());
    }

    #[test]
    fn check_ok() {
        let status = Status::default();
        assert!(status.ok());
    }

    #[test]
    fn error_message() {
        let mut status = Status::new(error::INVALID_ARGUMENT, "");
        assert!(!status.ok());
        assert_eq!("", status.error_message());
        assert_eq!("", status.message());
        assert_eq!("INVALID_ARGUMENT", status.to_string());
        status = Status::new(error::INVALID_ARGUMENT, "msg");
        assert!(!status.ok());
        assert_eq!("msg", status.error_message());
        assert_eq!("msg", status.message());
        assert_eq!("INVALID_ARGUMENT:msg", status.to_string());
        status = Status::new(error::OK, "msg");
        assert!(status.ok());
        assert_eq!("", status.error_message());
        assert_eq!("", status.message());
        assert_eq!("OK", status.to_string());
    }

    #[test]
    fn copy() {
        let a = Status::new(error::UNKNOWN, "message");
        let b = a.clone();
        assert_eq!(a.to_string(), b.to_string());
    }

    #[test]
    fn assign() {
        let a = Status::new(error::UNKNOWN, "message");
        let mut b = Status::default();
        b.clone_from(&a);
        assert_eq!(a.to_string(), b.to_string());
    }

    #[test]
    fn assign_empty() {
        let b = Status::default();
        let mut a = Status::new(error::UNKNOWN, "message");
        a.clone_from(&b);
        assert_eq!("OK", a.to_string());
        assert!(b.ok());
        assert!(a.ok());
    }

    #[test]
    fn equals_ok() {
        assert_eq!(*Status::status_ok(), Status::default());
    }

    #[test]
    fn equals_same() {
        let a = Status::new(error::CANCELLED, "message");
        let b = Status::new(error::CANCELLED, "message");
        assert_eq!(a, b);
    }

    #[test]
    fn equals_copy() {
        let a = Status::new(error::CANCELLED, "message");
        let b = a.clone();
        assert_eq!(a, b);
    }

    #[test]
    fn equals_different_code() {
        let a = Status::new(error::CANCELLED, "message");
        let b = Status::new(error::UNKNOWN, "message");
        assert_ne!(a, b);
    }

    #[test]
    fn equals_different_message() {
        let a = Status::new(error::CANCELLED, "message");
        let b = Status::new(error::CANCELLED, "another");
        assert_ne!(a, b);
    }

    #[test]
    fn save_ok_to() {
        let mut status_proto = StatusProto::default();
        Status::status_ok().save_to(&mut status_proto);
        assert_eq!(status_proto.code(), error::OK);
        assert!(status_proto.error_message().is_empty());
    }

    #[test]
    fn save_to() {
        let status = Status::new(error::INVALID_ARGUMENT, "argument error");
        let mut status_proto = StatusProto::default();
        status.save_to(&mut status_proto);
        assert_eq!(status_proto.code(), status.error_code());
        assert_eq!(status_proto.error_message(), status.error_message());
    }

    #[test]
    fn restore_from_ok() {
        let status_proto = StatusProto {
            code: Some(error::OK),
            error_message: Some("invalid error".to_string()),
            ..Default::default()
        };
        let mut status = Status::default();
        status.restore_from(&status_proto);
        assert_eq!(status.error_code(), status_proto.code());
        // Error messages are ignored for OK status objects.
        assert!(status.error_message().is_empty());
        assert!(status.ok());
    }

    #[test]
    fn restore_from_non_ok() {
        let status_proto = StatusProto {
            code: Some(error::INVALID_ARGUMENT),
            error_message: Some("argument error".to_string()),
            ..Default::default()
        };
        let mut status = Status::default();
        status.restore_from(&status_proto);
        assert_eq!(status.error_code(), status_proto.code());
        assert_eq!(status.error_message(), status_proto.error_message());
    }

    #[test]
    fn restore_from_unknown_code_keeps_it() {
        let status_proto = StatusProto {
            code: Some(99),
            error_message: Some("m".to_string()),
            ..Default::default()
        };
        let mut status = Status::default();
        status.restore_from(&status_proto);
        assert_eq!(status.error_code(), 99);
        assert_eq!("ILLEGAL[99]:m", status.to_string());
    }

    #[test]
    fn convert_status_to_string() {
        let status_pairs: [(Status, &str); 17] = [
            (Status::status_ok().clone(), "OK"),
            (
                Status::new(error::CANCELLED, "Cancelled"),
                "CANCELLED:Cancelled",
            ),
            (Status::new(error::UNKNOWN, "Unknown"), "UNKNOWN:Unknown"),
            (
                Status::new(error::INVALID_ARGUMENT, "Invalid argument"),
                "INVALID_ARGUMENT:Invalid argument",
            ),
            (
                Status::new(error::DEADLINE_EXCEEDED, "Deadline exceeded"),
                "DEADLINE_EXCEEDED:Deadline exceeded",
            ),
            (
                Status::new(error::NOT_FOUND, "Not found"),
                "NOT_FOUND:Not found",
            ),
            (
                Status::new(error::ALREADY_EXISTS, "Already exists"),
                "ALREADY_EXISTS:Already exists",
            ),
            (
                Status::new(error::PERMISSION_DENIED, "Permission denied"),
                "PERMISSION_DENIED:Permission denied",
            ),
            (
                Status::new(error::UNAUTHENTICATED, "Unathenticated"),
                "UNAUTHENTICATED:Unathenticated",
            ),
            (
                Status::new(error::RESOURCE_EXHAUSTED, "Resourse exhausted"),
                "RESOURCE_EXHAUSTED:Resourse exhausted",
            ),
            (
                Status::new(error::FAILED_PRECONDITION, "Failed precondition"),
                "FAILED_PRECONDITION:Failed precondition",
            ),
            (Status::new(error::ABORTED, "Aborted"), "ABORTED:Aborted"),
            (
                Status::new(error::OUT_OF_RANGE, "Out of range"),
                "OUT_OF_RANGE:Out of range",
            ),
            (
                Status::new(error::UNIMPLEMENTED, "Unimplemented"),
                "UNIMPLEMENTED:Unimplemented",
            ),
            (
                Status::new(error::INTERNAL, "Internal"),
                "INTERNAL:Internal",
            ),
            (
                Status::new(error::UNAVAILABLE, "Unavailable"),
                "UNAVAILABLE:Unavailable",
            ),
            (
                Status::new(error::DATA_LOSS, "Data loss"),
                "DATA_LOSS:Data loss",
            ),
        ];
        for (status, expected) in status_pairs.iter() {
            assert_eq!(status.to_string(), *expected);
        }
    }

    /// The C++ test posts the wrapped callback to a sequence after its handler
    /// is deleted. The callback is then dropped unrun, so it gets the failure.
    #[test]
    fn callback_after_deletion() {
        let result: Rc<RefCell<Option<Status>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&result);
        let scoped = Scoped::new(
            Box::new(move |status: Status| {
                *sink.borrow_mut() = Some(status);
            }),
            Status::new(error::UNAVAILABLE, "Handler destructed"),
        );
        // The pending task that holds `scoped` is destroyed unrun.
        drop(scoped);
        let got = result.borrow().clone();
        assert_eq!(
            got,
            Some(Status::new(error::UNAVAILABLE, "Handler destructed"))
        );
    }

    #[test]
    fn scoped_run_passes_value_and_skips_failure() {
        let result: Rc<RefCell<Vec<Status>>> = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&result);
        let scoped = Scoped::new(
            Box::new(move |status: Status| sink.borrow_mut().push(status)),
            Status::new(error::UNAVAILABLE, "Handler destructed"),
        );
        scoped.run(Status::status_ok().clone());
        assert_eq!(*result.borrow(), vec![Status::default()]);
    }
}
