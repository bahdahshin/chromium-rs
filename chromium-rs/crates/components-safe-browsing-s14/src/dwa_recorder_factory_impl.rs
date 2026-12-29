// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/dwa/dwa_recorder_factory_impl.{h,cc}`.
//!
//! The C++ `mojo::MakeSelfOwnedReceiver` keeps the implementation alive until
//! its pipe closes. Here, `create` returns the `Receiver` for the caller to
//! keep. The receivers of the recorder interfaces that this factory binds are
//! kept in the factory, so they stay open as long as the factory does.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_mojom::bindings::{PendingReceiver, PendingRemote, Receiver};
use chromium_mojom::components::metrics::dwa::mojom::dwa_interface::{
    DwaRecorderClientInterface, DwaRecorderFactory, DwaRecorderInterface as DwaRecorderMojom,
};
use components_metrics_s3::dwa_recorder::DwaRecorder;
use components_password_manager_s12::dwa_recorder_interface::DwaRecorderInterface;

/// `metrics::dwa::DwaRecorderFactoryImpl`: the mojo `DwaRecorderFactory`.
/// It wraps the `DwaRecorder` that it was created for.
pub struct DwaRecorderFactoryImpl {
    dwa_recorder: Rc<RefCell<DwaRecorder>>,
    // The receivers of the recorder interfaces bound by this factory. Each one
    // closes its pipe when dropped, so they are kept here.
    recorder_receivers: RefCell<Vec<Receiver<dyn DwaRecorderMojom>>>,
}

impl DwaRecorderFactoryImpl {
    /// Creates the factory for `dwa_recorder`.
    pub fn new(dwa_recorder: Rc<RefCell<DwaRecorder>>) -> Self {
        Self {
            dwa_recorder,
            recorder_receivers: RefCell::new(Vec::new()),
        }
    }

    /// Binds the lifetime of a `DwaRecorderFactory` implementation to the
    /// lifetime of `receiver`. The returned receiver is the handle the caller
    /// keeps, as the self-owned receiver is in C++.
    pub fn create(
        dwa_recorder: Rc<RefCell<DwaRecorder>>,
        receiver: PendingReceiver<dyn DwaRecorderFactory>,
    ) -> Receiver<dyn DwaRecorderFactory> {
        let target: Rc<dyn DwaRecorderFactory> = Rc::new(Self::new(dwa_recorder));
        receiver.bind(target)
    }
}

impl DwaRecorderFactory for DwaRecorderFactoryImpl {
    /// `CreateDwaRecorder`. `client_remote` is not used, and it is dropped at
    /// the end of this call, as in C++.
    fn create_dwa_recorder(
        &self,
        receiver: PendingReceiver<dyn DwaRecorderMojom>,
        client_remote: PendingRemote<dyn DwaRecorderClientInterface>,
    ) {
        let _ = client_remote;
        let bound = DwaRecorderInterface::create(Rc::clone(&self.dwa_recorder), receiver);
        self.recorder_receivers.borrow_mut().push(bound);
    }
}
