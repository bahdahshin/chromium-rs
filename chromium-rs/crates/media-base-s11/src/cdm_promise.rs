// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/cdm_promise.h` and `.cc`.
//!
//! A promise is resolved or rejected exactly once, and the owner frees it
//! afterwards. The C++ class hierarchy is split here into the trait
//! [`CdmPromise`], the typed trait [`CdmPromiseTemplate`], and the state that
//! the base class keeps, [`CdmPromiseState`]. A concrete promise holds the
//! state, calls [`reject_promise_on_destruction`] from its `Drop` when it is
//! not settled, and implements [`CdmPromise::resolve_value`] with
//! [`resolve_erased`].

use crate::cdm_key_information::KeyStatus;

/// `CdmPromise::Exception`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exception {
    NotSupportedError = 0,
    InvalidStateError = 1,
    QuotaExceededError = 2,
    TypeError = 3,
}

/// `CdmPromise::EXCEPTION_MAX`.
pub const EXCEPTION_MAX: Exception = Exception::TypeError;

/// `CdmPromise::ResolveParameterType`: the type that a promise is resolved
/// with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResolveParameterType {
    VoidType,
    IntType,
    StringType,
    KeyStatusType,
}

/// `CdmPromise::SystemCode`. Values below `MIN_VALUE` are reserved for errors
/// reported by the CDM. The values are reported to UMA, so they never change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum SystemCode {
    Ok = 1_000_000,
    Failure = 1_000_001,
    Aborted = 1_000_002,
    ConnectionError = 1_000_003,
}

/// `CdmPromise::SystemCode::kMinValue`.
pub const SYSTEM_CODE_MIN_VALUE: u32 = SystemCode::Ok as u32;

/// `CdmPromise::SystemCode::kMaxValue`.
pub const SYSTEM_CODE_MAX_VALUE: u32 = SystemCode::ConnectionError as u32;

/// The value that a promise is resolved with, for the type-checked resolution
/// of `CdmPromiseAdapter::ResolvePromise`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResolveValue {
    Void,
    Int(i32),
    String(String),
    KeyStatus(KeyStatus),
}

/// A type that a promise can be resolved with. The C++ `CdmPromiseTraits<T>`.
pub trait ResolveParameter: Sized {
    /// `CdmPromiseTraits<T>::kType`.
    const TYPE: ResolveParameterType;

    /// Wraps the value for [`CdmPromise::resolve_value`].
    fn into_resolve_value(self) -> ResolveValue;

    /// Unwraps the value, or returns `None` if it has another type.
    fn from_resolve_value(value: ResolveValue) -> Option<Self>;
}

impl ResolveParameter for () {
    const TYPE: ResolveParameterType = ResolveParameterType::VoidType;

    fn into_resolve_value(self) -> ResolveValue {
        ResolveValue::Void
    }

    fn from_resolve_value(value: ResolveValue) -> Option<Self> {
        match value {
            ResolveValue::Void => Some(()),
            _ => None,
        }
    }
}

impl ResolveParameter for i32 {
    const TYPE: ResolveParameterType = ResolveParameterType::IntType;

    fn into_resolve_value(self) -> ResolveValue {
        ResolveValue::Int(self)
    }

    fn from_resolve_value(value: ResolveValue) -> Option<Self> {
        match value {
            ResolveValue::Int(v) => Some(v),
            _ => None,
        }
    }
}

impl ResolveParameter for String {
    const TYPE: ResolveParameterType = ResolveParameterType::StringType;

    fn into_resolve_value(self) -> ResolveValue {
        ResolveValue::String(self)
    }

    fn from_resolve_value(value: ResolveValue) -> Option<Self> {
        match value {
            ResolveValue::String(v) => Some(v),
            _ => None,
        }
    }
}

impl ResolveParameter for KeyStatus {
    const TYPE: ResolveParameterType = ResolveParameterType::KeyStatusType;

    fn into_resolve_value(self) -> ResolveValue {
        ResolveValue::KeyStatus(self)
    }

    fn from_resolve_value(value: ResolveValue) -> Option<Self> {
        match value {
            ResolveValue::KeyStatus(v) => Some(v),
            _ => None,
        }
    }
}

/// `CdmPromise`: the part of a promise that does not depend on the type of the
/// result.
pub trait CdmPromise {
    /// Reports that the operation failed. `system_code` is a key system value,
    /// or 0 if there is none. `error_message` is optional text.
    fn reject(&mut self, exception_code: Exception, system_code: u32, error_message: &str);

    /// The type that the promise is resolved with.
    fn get_resolve_parameter_type(&self) -> ResolveParameterType;

    /// Resolves the promise with a value of its own type, which is the
    /// `static_cast` and `resolve` of `CdmPromiseAdapter::ResolvePromise`.
    /// Returns false, and does nothing, if the value has another type.
    fn resolve_value(&mut self, value: ResolveValue) -> bool;
}

/// `CdmPromiseTemplate<T>::resolve`: resolves the promise with a value of type
/// `T`.
pub trait CdmPromiseTemplate<T>: CdmPromise {
    fn resolve(&mut self, result: T);
}

/// Resolves `promise` with `value` if the value has the type `T`. This is the
/// body of [`CdmPromise::resolve_value`] for a promise of type `T`.
pub fn resolve_erased<T, P>(promise: &mut P, value: ResolveValue) -> bool
where
    T: ResolveParameter,
    P: CdmPromiseTemplate<T> + ?Sized,
{
    match T::from_resolve_value(value) {
        Some(result) => {
            promise.resolve(result);
            true
        }
        None => false,
    }
}

/// The message of a promise that is rejected when it is destroyed unsettled.
pub const REJECT_ON_DESTRUCTION_MESSAGE: &str =
    "Unfulfilled promise rejected automatically during destruction.";

/// `CdmPromiseTemplate::RejectPromiseOnDestruction`. A concrete promise calls
/// this from its `Drop` when it has not been settled.
pub fn reject_promise_on_destruction<P: CdmPromise + ?Sized>(promise: &mut P) {
    promise.reject(
        Exception::InvalidStateError,
        SystemCode::Aborted as u32,
        REJECT_ON_DESTRUCTION_MESSAGE,
    );
}

/// The state of a promise that the base class keeps: whether it has been
/// settled.
#[derive(Debug, Default)]
pub struct CdmPromiseState {
    is_settled: bool,
}

impl CdmPromiseState {
    /// `CdmPromiseTemplate()`: a promise that is not settled.
    pub fn new() -> Self {
        Self { is_settled: false }
    }

    /// `IsPromiseSettled`.
    pub fn is_promise_settled(&self) -> bool {
        self.is_settled
    }

    /// `MarkPromiseSettled`: a promise is settled only once.
    pub fn mark_promise_settled(&mut self) {
        debug_assert!(!self.is_settled, "Promise can only be settled once.");
        self.is_settled = true;
    }
}

impl Drop for CdmPromiseState {
    /// `~CdmPromiseTemplate`: the promise must have been settled. A concrete
    /// promise rejects itself in its own `Drop` before this runs.
    fn drop(&mut self) {
        debug_assert!(self.is_settled, "Promise destroyed while not settled.");
    }
}

/// `DoNothingCdmPromise`: a promise that does nothing. Used where the result is
/// ignored. The C++ template is used only with no result type, so this is not
/// generic.
#[derive(Debug, Default)]
pub struct DoNothingCdmPromise {
    state: CdmPromiseState,
}

impl DoNothingCdmPromise {
    pub fn new() -> Self {
        Self::default()
    }
}

impl CdmPromise for DoNothingCdmPromise {
    fn reject(&mut self, _exception_code: Exception, _system_code: u32, _error_message: &str) {
        self.state.mark_promise_settled();
    }

    fn get_resolve_parameter_type(&self) -> ResolveParameterType {
        <() as ResolveParameter>::TYPE
    }

    fn resolve_value(&mut self, value: ResolveValue) -> bool {
        resolve_erased::<(), Self>(self, value)
    }
}

impl CdmPromiseTemplate<()> for DoNothingCdmPromise {
    fn resolve(&mut self, _result: ()) {
        self.state.mark_promise_settled();
    }
}

/// Test support: promises that record what happens to them.
#[cfg(test)]
pub(crate) mod test_util {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// The events of the test promises, in order.
    pub type Log = Rc<RefCell<Vec<String>>>;

    /// The state of a test promise, with its name and log.
    pub struct RecordingState {
        pub state: CdmPromiseState,
        pub log: Log,
        pub name: &'static str,
    }

    impl RecordingState {
        pub fn new(name: &'static str, log: Log) -> Self {
            Self {
                state: CdmPromiseState::new(),
                log,
                name,
            }
        }

        pub fn record_reject(
            &mut self,
            exception_code: Exception,
            system_code: u32,
            message: &str,
        ) {
            self.state.mark_promise_settled();
            self.log.borrow_mut().push(format!(
                "{} reject {:?} {} {}",
                self.name, exception_code, system_code, message
            ));
        }
    }

    /// A promise that resolves with a `String`, and records its events.
    pub struct StringPromise(pub RecordingState);

    /// A promise that resolves with nothing, and records its events.
    pub struct VoidPromise(pub RecordingState);

    impl Drop for StringPromise {
        fn drop(&mut self) {
            if !self.0.state.is_promise_settled() {
                reject_promise_on_destruction(self);
            }
        }
    }

    impl Drop for VoidPromise {
        fn drop(&mut self) {
            if !self.0.state.is_promise_settled() {
                reject_promise_on_destruction(self);
            }
        }
    }

    impl CdmPromise for StringPromise {
        fn reject(&mut self, exception_code: Exception, system_code: u32, error_message: &str) {
            self.0
                .record_reject(exception_code, system_code, error_message);
        }

        fn get_resolve_parameter_type(&self) -> ResolveParameterType {
            <String as ResolveParameter>::TYPE
        }

        fn resolve_value(&mut self, value: ResolveValue) -> bool {
            resolve_erased::<String, Self>(self, value)
        }
    }

    impl CdmPromiseTemplate<String> for StringPromise {
        fn resolve(&mut self, result: String) {
            self.0.state.mark_promise_settled();
            self.0
                .log
                .borrow_mut()
                .push(format!("{} resolve {}", self.0.name, result));
        }
    }

    impl CdmPromise for VoidPromise {
        fn reject(&mut self, exception_code: Exception, system_code: u32, error_message: &str) {
            self.0
                .record_reject(exception_code, system_code, error_message);
        }

        fn get_resolve_parameter_type(&self) -> ResolveParameterType {
            <() as ResolveParameter>::TYPE
        }

        fn resolve_value(&mut self, value: ResolveValue) -> bool {
            resolve_erased::<(), Self>(self, value)
        }
    }

    impl CdmPromiseTemplate<()> for VoidPromise {
        fn resolve(&mut self, _result: ()) {
            self.0.state.mark_promise_settled();
            self.0
                .log
                .borrow_mut()
                .push(format!("{} resolve", self.0.name));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_util::*;
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn system_codes_match_the_cpp_values() {
        assert_eq!(SYSTEM_CODE_MIN_VALUE, 1_000_000);
        assert_eq!(SystemCode::Failure as u32, 1_000_001);
        assert_eq!(SystemCode::Aborted as u32, 1_000_002);
        assert_eq!(SYSTEM_CODE_MAX_VALUE, 1_000_003);
        assert_eq!(EXCEPTION_MAX as i32, 3);
    }

    #[test]
    fn resolve_parameter_types_follow_the_traits() {
        assert_eq!(
            <() as ResolveParameter>::TYPE,
            ResolveParameterType::VoidType
        );
        assert_eq!(
            <i32 as ResolveParameter>::TYPE,
            ResolveParameterType::IntType
        );
        assert_eq!(
            <String as ResolveParameter>::TYPE,
            ResolveParameterType::StringType
        );
        assert_eq!(
            <KeyStatus as ResolveParameter>::TYPE,
            ResolveParameterType::KeyStatusType
        );
    }

    #[test]
    fn resolve_erased_checks_the_type() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut promise = StringPromise(RecordingState::new("p", log.clone()));
        assert!(!promise.resolve_value(ResolveValue::Int(4)));
        assert!(log.borrow().is_empty());
        assert!(promise.resolve_value(ResolveValue::String("session".to_string())));
        assert_eq!(*log.borrow(), vec!["p resolve session".to_string()]);
        assert!(promise.0.state.is_promise_settled());
    }

    #[test]
    fn unsettled_promise_is_rejected_on_destruction() {
        let log = Rc::new(RefCell::new(Vec::new()));
        {
            let _promise = VoidPromise(RecordingState::new("p", log.clone()));
        }
        assert_eq!(
            *log.borrow(),
            vec![format!(
                "p reject InvalidStateError {} {}",
                SystemCode::Aborted as u32,
                REJECT_ON_DESTRUCTION_MESSAGE
            )]
        );
    }

    #[test]
    fn settled_promise_is_not_rejected_again() {
        let log = Rc::new(RefCell::new(Vec::new()));
        {
            let mut promise = VoidPromise(RecordingState::new("p", log.clone()));
            assert!(promise.resolve_value(ResolveValue::Void));
        }
        assert_eq!(*log.borrow(), vec!["p resolve".to_string()]);
    }

    #[test]
    fn do_nothing_promise_settles_on_either_call() {
        let mut resolved = DoNothingCdmPromise::new();
        assert_eq!(
            resolved.get_resolve_parameter_type(),
            ResolveParameterType::VoidType
        );
        assert!(resolved.resolve_value(ResolveValue::Void));
        assert!(resolved.state.is_promise_settled());

        let mut rejected = DoNothingCdmPromise::new();
        rejected.reject(Exception::TypeError, 0, "ignored");
        assert!(rejected.state.is_promise_settled());
    }
}
