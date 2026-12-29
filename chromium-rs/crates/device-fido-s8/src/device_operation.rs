// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/device_operation.h`: a per-device logic that is owned
//! by a task, and the generic interface to it.
//!
//! The C++ `base::SequencedTaskRunner::GetCurrentDefault()` is
//! [`current_default`] here: one task queue per thread.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use device_fido_s1::fido_constants::CtapDeviceResponseCode;

use crate::fido_device::{CancelToken, DeviceCallback, FidoDevice};

thread_local! {
    static CURRENT_DEFAULT: Rc<TaskQueue> = Rc::new(TaskQueue::default());
}

/// `SequencedTaskRunner::GetCurrentDefault()`: the task queue of this thread.
/// It is created on first use. A test runs it with `run_until_idle`.
pub fn current_default() -> Rc<TaskQueue> {
    CURRENT_DEFAULT.with(Rc::clone)
}

/// `GenericDeviceOperation`: a base for a `DeviceOperation` that can be held
/// without knowing its request and response types.
pub trait GenericDeviceOperation {
    /// `Start()`.
    fn start(&mut self);

    /// `Cancel()`: attempts to cancel the current operation. It is safe to call
    /// this before `start` and after the operation has completed.
    fn cancel(&mut self);
}

/// `DeviceOperation::DeviceResponseCallback`.
pub type DeviceResponseCallback<Response> =
    Box<dyn FnOnce(CtapDeviceResponseCode, Option<Response>)>;

/// `DeviceOperation<Request, Response>`: the state that a device operation
/// keeps, and the dispatch of a U2F command.
///
/// The device is shared (`Rc<RefCell<_>>`), since the task that owns the
/// operation and the operation both use it. The `Request` is owned here.
pub struct DeviceOperation<Request, Response> {
    device: Rc<RefCell<dyn FidoDevice>>,
    request: Request,
    callback: Option<DeviceResponseCallback<Response>>,
    token: Option<CancelToken>,
}

impl<Request, Response> DeviceOperation<Request, Response> {
    /// `DeviceOperation(FidoDevice*, Request, DeviceResponseCallback)`.
    pub fn new(
        device: Rc<RefCell<dyn FidoDevice>>,
        request: Request,
        callback: DeviceResponseCallback<Response>,
    ) -> Self {
        Self {
            device,
            request,
            callback: Some(callback),
            token: None,
        }
    }

    /// `DispatchU2FCommand()`. Sends `command` to the device. If there is no
    /// command, or the device is in an error state, `callback` is posted to the
    /// current sequence with no response, and the device is not used.
    pub fn dispatch_u2f_command(&mut self, command: Option<Vec<u8>>, callback: DeviceCallback) {
        let in_error_state = self.device.borrow().is_in_error_state();
        match command {
            Some(command) if !in_error_state => {
                let token = self.device.borrow_mut().device_transact(command, callback);
                self.token = Some(token);
            }
            _ => {
                current_default().post(move || callback(None));
            }
        }
    }

    /// `request()`.
    pub fn request(&self) -> &Request {
        &self.request
    }

    /// `device()`: the device of this operation.
    pub fn device(&self) -> Rc<RefCell<dyn FidoDevice>> {
        self.device.clone()
    }

    /// `callback()`: takes the callback out. It can be taken once, as the C++
    /// moves it out.
    pub fn take_callback(&mut self) -> Option<DeviceResponseCallback<Response>> {
        self.callback.take()
    }

    /// `token_`: the token of the request in progress, if any.
    pub fn token(&self) -> Option<CancelToken> {
        self.token
    }

    /// Sets `token_`.
    pub fn set_token(&mut self, token: Option<CancelToken>) {
        self.token = token;
    }
}
