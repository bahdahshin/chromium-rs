// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Fakes of `fake_service_connection.h` and `fake_service_context.h` of
//! `chromeos/services/chromebox_for_meetings/public/cpp`, for the tests of
//! this crate. They are not part of the ported API.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{Handle, PendingReceiver, PendingRemote};

use crate::chromebox_service_connection::{
    CfmServiceAdaptor, CfmServiceContext, ServiceConnection,
};

/// `FakeServiceConnectionImpl::FakeBootstrapCallback`.
pub type BootstrapCallback = Box<dyn FnOnce(PendingReceiver<dyn CfmServiceContext>, bool)>;

/// The state that the posted tasks of the fake use.
struct Shared {
    queue: TaskQueue,
    callback: RefCell<Option<BootstrapCallback>>,
}

/// `FakeServiceConnectionImpl`: hands the receiver to the callback that the
/// test set, with success, in a posted task.
pub struct FakeServiceConnection(Rc<Shared>);

impl FakeServiceConnection {
    pub fn new(queue: TaskQueue) -> Self {
        FakeServiceConnection(Rc::new(Shared {
            queue,
            callback: RefCell::new(None),
        }))
    }

    /// `SetCallback`.
    pub fn set_callback(&self, callback: BootstrapCallback) {
        *self.0.callback.borrow_mut() = Some(callback);
    }
}

/// `FakeServiceConnectionImpl::CfMContextServiceStarted`.
fn cf_m_context_service_started(
    shared: &Rc<Shared>,
    receiver: PendingReceiver<dyn CfmServiceContext>,
    is_available: bool,
) {
    let callback = shared.callback.borrow_mut().take();
    let Some(callback) = callback else {
        drop(receiver);
        return;
    };
    if !is_available {
        callback(receiver, false);
        return;
    }
    // The connection is established; the callback runs in a later task.
    shared.queue.post(move || callback(receiver, true));
}

impl ServiceConnection for FakeServiceConnection {
    fn bind_service_context(&self, receiver: PendingReceiver<dyn CfmServiceContext>) {
        let shared = self.0.clone();
        self.0
            .queue
            .post(move || cf_m_context_service_started(&shared, receiver, true));
    }
}

/// `FakeCfmServiceContext::FakeProvideAdaptorCallback`.
pub type ProvideAdaptorCallback =
    Box<dyn FnOnce(String, PendingRemote<dyn CfmServiceAdaptor>, Box<dyn FnOnce(bool)>)>;

/// `FakeCfmServiceContext::FakeRequestBindServiceCallback`.
pub type RequestBindServiceCallback = Box<dyn FnOnce(String, Handle, Box<dyn FnOnce(bool)>)>;

/// `FakeCfmServiceContext`: the test sets what `ProvideAdaptor` and
/// `RequestBindService` do.
#[derive(Default)]
pub struct FakeCfmServiceContext {
    provide_adaptor: RefCell<Option<ProvideAdaptorCallback>>,
    request_bind_service: RefCell<Option<RequestBindServiceCallback>>,
}

impl FakeCfmServiceContext {
    /// `SetFakeProvideAdaptorCallback`.
    pub fn set_fake_provide_adaptor_callback(&self, callback: ProvideAdaptorCallback) {
        *self.provide_adaptor.borrow_mut() = Some(callback);
    }

    /// `SetFakeRequestBindServiceCallback`.
    pub fn set_fake_request_bind_service_callback(&self, callback: RequestBindServiceCallback) {
        *self.request_bind_service.borrow_mut() = Some(callback);
    }
}

impl CfmServiceContext for FakeCfmServiceContext {
    fn provide_adaptor(
        &self,
        interface_name: String,
        adaptor_remote: PendingRemote<dyn CfmServiceAdaptor>,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        let fake = self
            .provide_adaptor
            .borrow_mut()
            .take()
            .expect("SetFakeProvideAdaptorCallback was not called");
        fake(interface_name, adaptor_remote, callback);
    }

    fn request_bind_service(
        &self,
        interface_name: String,
        receiver_pipe: Handle,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        let fake = self
            .request_bind_service
            .borrow_mut()
            .take()
            .expect("SetFakeRequestBindServiceCallback was not called");
        fake(interface_name, receiver_pipe, callback);
    }
}
