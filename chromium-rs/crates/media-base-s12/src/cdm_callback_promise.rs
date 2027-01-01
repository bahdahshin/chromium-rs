// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/cdm_callback_promise.h`: a CDM promise that runs
//! callbacks when it is resolved or rejected.
//!
//! The C++ class is variadic, and is instantiated for `()` and `std::string`.
//! Here it is generic over the one resolve type `T`: `()` or `String`.
//! The resolve callback takes the result by value, where C++ takes a const
//! reference.

use media_base_s11::cdm_promise::{
    resolve_erased, CdmPromise, CdmPromiseState, CdmPromiseTemplate, Exception, ResolveParameter,
    ResolveParameterType, ResolveValue, SystemCode, REJECT_ON_DESTRUCTION_MESSAGE,
};

/// `PromiseRejectedCB`: the exception, the system code and the message.
pub type PromiseRejectedCb = Box<dyn FnOnce(Exception, u32, &str)>;

/// `media::CdmCallbackPromise<T>`.
pub struct CdmCallbackPromise<T> {
    resolve_cb: Option<Box<dyn FnOnce(T)>>,
    reject_cb: Option<PromiseRejectedCb>,
    state: CdmPromiseState,
}

impl<T> CdmCallbackPromise<T> {
    /// Constructs a promise that runs `resolve_cb` or `reject_cb`, once.
    pub fn new(resolve_cb: Box<dyn FnOnce(T)>, reject_cb: PromiseRejectedCb) -> Self {
        Self {
            resolve_cb: Some(resolve_cb),
            reject_cb: Some(reject_cb),
            state: CdmPromiseState::new(),
        }
    }
}

impl<T> Drop for CdmCallbackPromise<T> {
    /// `~CdmCallbackPromise`: an unsettled promise is rejected.
    fn drop(&mut self) {
        if self.state.is_promise_settled() {
            return;
        }
        self.state.mark_promise_settled();
        if let Some(reject_cb) = self.reject_cb.take() {
            reject_cb(
                Exception::InvalidStateError,
                SystemCode::Aborted as u32,
                REJECT_ON_DESTRUCTION_MESSAGE,
            );
        }
    }
}

impl<T: ResolveParameter> CdmPromise for CdmCallbackPromise<T> {
    fn reject(&mut self, exception_code: Exception, system_code: u32, error_message: &str) {
        self.state.mark_promise_settled();
        if let Some(reject_cb) = self.reject_cb.take() {
            reject_cb(exception_code, system_code, error_message);
        }
    }

    fn get_resolve_parameter_type(&self) -> ResolveParameterType {
        T::TYPE
    }

    fn resolve_value(&mut self, value: ResolveValue) -> bool {
        resolve_erased::<T, Self>(self, value)
    }
}

impl<T: ResolveParameter> CdmPromiseTemplate<T> for CdmCallbackPromise<T> {
    fn resolve(&mut self, result: T) {
        self.state.mark_promise_settled();
        if let Some(resolve_cb) = self.resolve_cb.take() {
            resolve_cb(result);
        }
    }
}

#[cfg(test)]
#[path = "cdm_callback_promise_tests.rs"]
mod tests;
