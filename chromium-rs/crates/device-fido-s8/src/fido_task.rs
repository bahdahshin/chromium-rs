// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/fido_task.h` and `device/fido/fido_task.cc`: the base of
//! the per-device request logic that MakeCredential and GetAssertion share.
//!
//! The C++ constructor posts `StartTask` to the current sequence, through a
//! weak pointer to the task. [`post_start_task`] does the same with a `Weak`
//! reference, so a task that is dropped before it starts does nothing.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::device_operation::current_default;
use crate::fido_device::FidoDevice;

/// `device::FidoTask`: the per-device request logic. The implementer embeds a
/// [`FidoTaskBase`], and returns its device from [`FidoTask::device`].
pub trait FidoTask {
    /// `Cancel()`: attempts to cancel the operation. It may be called at any
    /// time, and is not always effective.
    fn cancel(&mut self);

    /// `StartTask()`: starts the request on the device. It runs on the current
    /// sequence, after the constructor has returned.
    fn start_task(&mut self);

    /// `device()`: the device of this task.
    fn device(&self) -> Rc<RefCell<dyn FidoDevice>>;
}

/// The state that `FidoTask` keeps: the device.
pub struct FidoTaskBase {
    device: Rc<RefCell<dyn FidoDevice>>,
}

impl FidoTaskBase {
    /// `FidoTask(FidoDevice* device)`. The device must already know its
    /// protocol, as `SupportedProtocolIsInitialized` says.
    pub fn new(device: Rc<RefCell<dyn FidoDevice>>) -> Self {
        debug_assert!(device.borrow().supported_protocol_is_initialized());
        Self { device }
    }

    /// `FidoTask::device()`.
    pub fn device(&self) -> Rc<RefCell<dyn FidoDevice>> {
        self.device.clone()
    }
}

/// The part of the `FidoTask` constructor that posts `StartTask`. Call it once
/// the task is held in its `Rc`.
pub fn post_start_task<T: FidoTask + 'static>(task: &Rc<RefCell<T>>) {
    let weak: Weak<RefCell<T>> = Rc::downgrade(task);
    current_default().post(move || {
        if let Some(task) = weak.upgrade() {
            task.borrow_mut().start_task();
        }
    });
}
