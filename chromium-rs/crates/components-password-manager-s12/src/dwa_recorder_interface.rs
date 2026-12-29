// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/dwa/dwa_recorder_interface.{h,cc}`.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_mojom::bindings::{PendingReceiver, Receiver};
use chromium_mojom::components::metrics::dwa::mojom::dwa_interface::{
    DwaEntry, DwaRecorderInterface as DwaRecorderMojom,
};
use components_metrics_s3::dwa_recorder::DwaRecorder;

/// The mojo implementation of `metrics::dwa::mojom::DwaRecorderInterface`.
pub struct DwaRecorderInterface {
    dwa_recorder: Rc<RefCell<DwaRecorder>>,
}

impl DwaRecorderInterface {
    /// Creates the interface for `dwa_recorder`.
    pub fn new(dwa_recorder: Rc<RefCell<DwaRecorder>>) -> Self {
        Self { dwa_recorder }
    }

    /// The recorder that this interface was created for.
    pub fn dwa_recorder(&self) -> &Rc<RefCell<DwaRecorder>> {
        &self.dwa_recorder
    }

    /// Binds `receiver` to a new interface for `dwa_recorder`.
    ///
    /// The C++ version uses a self-owned receiver, which lives as long as its
    /// pipe. Here the pipe keeps the interface alive, and the returned
    /// [`Receiver`] is the handle that the caller keeps.
    pub fn create(
        dwa_recorder: Rc<RefCell<DwaRecorder>>,
        receiver: PendingReceiver<dyn DwaRecorderMojom>,
    ) -> Receiver<dyn DwaRecorderMojom> {
        let target: Rc<dyn DwaRecorderMojom> = Rc::new(Self::new(dwa_recorder));
        receiver.bind(target)
    }
}

impl DwaRecorderMojom for DwaRecorderInterface {
    /// The C++ body is empty, so the entry is dropped here as well.
    fn add_entry(&self, _dwa_entry: DwaEntry) {}
}
