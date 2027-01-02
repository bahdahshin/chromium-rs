// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/mojo/services/mojo_cdm_promise.h` and `.cc`.
//!
//! A `MojoCdmPromise` runs a callback with the `CdmPromiseResult` that is sent
//! over Mojo, and with the resolved value. The C++ template parameters `F` and
//! `T...` become the type `T` of the value, and the callback is a closure of
//! type `FnOnce(CdmPromiseResult, T)`. The promise with no value is
//! `FnOnce(CdmPromiseResult, ())`.
//!
//! The C++ `CdmPromiseTemplate` base class is [`CdmPromiseState`] and the
//! `RejectPromiseOnDestruction` of the base is [`reject_promise_on_destruction`].

use chromium_mojom::media::mojo::mojom::content_decryption_module::{
    CdmPromiseResult, CdmPromiseResult_Exception,
};
use media_base_s11::cdm_key_information::KeyStatus;
use media_base_s11::cdm_promise::{
    reject_promise_on_destruction, resolve_erased, CdmPromise, CdmPromiseState, CdmPromiseTemplate,
    Exception, ResolveParameter, ResolveParameterType, ResolveValue,
};

/// The value that a `T()` of the C++ template gives for a type `T` of a
/// promise: the value-initialised value, `0` for a `KeyStatus`.
pub trait MojoPromiseValue: ResolveParameter {
    /// `T()`.
    fn value_initialized() -> Self;
}

impl MojoPromiseValue for () {
    fn value_initialized() -> Self {}
}

impl MojoPromiseValue for String {
    fn value_initialized() -> Self {
        String::new()
    }
}

impl MojoPromiseValue for KeyStatus {
    fn value_initialized() -> Self {
        KeyStatus::Usable
    }
}

/// `GetRejectResult()`: the result of a rejected promise.
fn get_reject_result(
    exception: Exception,
    system_code: u32,
    error_message: &str,
) -> CdmPromiseResult {
    CdmPromiseResult {
        success: false,
        exception: CdmPromiseResult_Exception(exception as i32),
        system_code,
        error_message: error_message.to_string(),
    }
}

/// A promise that calls `callback` with the Mojo result and the value it is
/// resolved or rejected with. The C++ `MojoCdmPromise<F, T...>`.
pub struct MojoCdmPromise<T, F>
where
    T: MojoPromiseValue,
    F: FnOnce(CdmPromiseResult, T),
{
    state: CdmPromiseState,
    // The callback runs once, and only while the promise is not settled.
    callback: Option<F>,
    _value: std::marker::PhantomData<T>,
}

impl<T, F> MojoCdmPromise<T, F>
where
    T: MojoPromiseValue,
    F: FnOnce(CdmPromiseResult, T),
{
    /// `MojoCdmPromise(CallbackType callback)`. The callback can never be null,
    /// so the C++ `CHECK` of the constructor is always true here.
    pub fn new(callback: F) -> Self {
        Self {
            state: CdmPromiseState::new(),
            callback: Some(callback),
            _value: std::marker::PhantomData,
        }
    }

    /// Runs the callback once. The promise is settled before the callback runs, so
    /// a callback that looks at the promise sees it settled.
    fn run_callback(&mut self, result: CdmPromiseResult, value: T) {
        self.state.mark_promise_settled();
        if let Some(callback) = self.callback.take() {
            callback(result, value);
        }
    }
}

impl<T, F> CdmPromise for MojoCdmPromise<T, F>
where
    T: MojoPromiseValue,
    F: FnOnce(CdmPromiseResult, T),
{
    fn reject(&mut self, exception: Exception, system_code: u32, error_message: &str) {
        self.state.mark_promise_settled();
        let result = get_reject_result(exception, system_code, error_message);
        if let Some(callback) = self.callback.take() {
            callback(result, T::value_initialized());
        }
    }

    fn get_resolve_parameter_type(&self) -> ResolveParameterType {
        T::TYPE
    }

    fn resolve_value(&mut self, value: ResolveValue) -> bool {
        resolve_erased::<T, Self>(self, value)
    }
}

impl<T, F> CdmPromiseTemplate<T> for MojoCdmPromise<T, F>
where
    T: MojoPromiseValue,
    F: FnOnce(CdmPromiseResult, T),
{
    fn resolve(&mut self, result: T) {
        let cdm_promise_result = CdmPromiseResult {
            success: true,
            ..CdmPromiseResult::default()
        };
        self.run_callback(cdm_promise_result, result);
    }
}

impl<T, F> Drop for MojoCdmPromise<T, F>
where
    T: MojoPromiseValue,
    F: FnOnce(CdmPromiseResult, T),
{
    fn drop(&mut self) {
        if self.state.is_promise_settled() {
            return;
        }
        // An unsettled promise has its callback: it is taken out only when it runs,
        // and running it settles the promise.
        reject_promise_on_destruction(self);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use media_base_s11::cdm_promise::{SystemCode, REJECT_ON_DESTRUCTION_MESSAGE};

    use super::*;

    type Log<T> = Rc<RefCell<Vec<(CdmPromiseResult, T)>>>;

    #[test]
    fn resolve_runs_callback_with_success_and_value() {
        let log: Log<KeyStatus> = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&log);
        let mut promise = MojoCdmPromise::new(move |result, value| {
            sink.borrow_mut().push((result, value));
        });
        promise.resolve(KeyStatus::InternalError);
        let calls = log.borrow();
        assert_eq!(calls.len(), 1);
        assert!(calls[0].0.success);
        assert_eq!(calls[0].0.error_message, "");
        assert_eq!(calls[0].1, KeyStatus::InternalError);
    }

    #[test]
    fn reject_runs_callback_with_failure_and_value_initialized() {
        let log: Log<String> = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&log);
        let mut promise = MojoCdmPromise::new(move |result, value| {
            sink.borrow_mut().push((result, value));
        });
        promise.reject(Exception::QuotaExceededError, 42, "quota");
        let calls = log.borrow();
        assert_eq!(calls.len(), 1);
        assert!(!calls[0].0.success);
        assert_eq!(calls[0].0.exception, CdmPromiseResult_Exception(2));
        assert_eq!(calls[0].0.system_code, 42);
        assert_eq!(calls[0].0.error_message, "quota");
        assert_eq!(calls[0].1, "");
    }

    #[test]
    fn unsettled_promise_is_rejected_on_drop() {
        let log: Log<()> = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&log);
        {
            let _promise = MojoCdmPromise::new(move |result, ()| {
                sink.borrow_mut().push((result, ()));
            });
        }
        let calls = log.borrow();
        assert_eq!(calls.len(), 1);
        assert!(!calls[0].0.success);
        assert_eq!(calls[0].0.exception, CdmPromiseResult_Exception(1));
        assert_eq!(calls[0].0.system_code, SystemCode::Aborted as u32);
        assert_eq!(calls[0].0.error_message, REJECT_ON_DESTRUCTION_MESSAGE);
    }

    #[test]
    fn settled_promise_runs_callback_once() {
        let log: Log<()> = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&log);
        {
            let mut promise = MojoCdmPromise::new(move |result, ()| {
                sink.borrow_mut().push((result, ()));
            });
            promise.resolve(());
        }
        assert_eq!(log.borrow().len(), 1);
        assert!(log.borrow()[0].0.success);
    }

    #[test]
    fn resolve_value_checks_the_type() {
        let mut promise = MojoCdmPromise::new(|_result: CdmPromiseResult, _value: String| {});
        assert_eq!(
            promise.get_resolve_parameter_type(),
            ResolveParameterType::StringType
        );
        assert!(!promise.resolve_value(ResolveValue::Int(1)));
        assert!(promise.resolve_value(ResolveValue::String("key".to_string())));
    }
}
