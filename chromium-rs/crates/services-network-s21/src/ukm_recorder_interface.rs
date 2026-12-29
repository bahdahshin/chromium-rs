// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/metrics/ukm_recorder_interface.{h,cc}`: the browser side
//! of the UKM mojo interface. Each call of a renderer or another process is
//! passed on to the `ukm::UkmRecorder` of this process.
//!
//! Differences from the C++:
//! - The C++ holds a `raw_ptr` to the recorder, which does not own it. Here
//!   the object holds a `Weak`. When the recorder has been dropped, the calls
//!   do nothing, where the C++ would use a dangling pointer.
//! - `MakeSelfOwnedReceiver` is not available. [`UkmRecorderInterface::create`]
//!   returns the `Receiver` of the pipe. The caller keeps it, and the object
//!   lives as long as the pipe is open and the receiver is kept.
//! - The C++ file has no unit test, and neither does this module.

use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingReceiver, Receiver};
use chromium_mojom::services::metrics::public::mojom::ukm_interface::{
    UkmEntry, UkmRecorderInterface as Mojom,
};
use services_network_s8::metrics::public::cpp::ukm_recorder::UkmRecorder;
use url_parse_s1::gurl;

/// `metrics::UkmRecorderInterface`.
pub struct UkmRecorderInterface {
    /// `ukm_recorder_`: the recorder that the calls are passed to.
    ukm_recorder: Weak<dyn UkmRecorder>,
}

impl UkmRecorderInterface {
    /// `UkmRecorderInterface::UkmRecorderInterface`.
    pub fn new(ukm_recorder: &Rc<dyn UkmRecorder>) -> Self {
        Self {
            ukm_recorder: Rc::downgrade(ukm_recorder),
        }
    }

    /// `UkmRecorderInterface::Create`. Binds `receiver` to a new interface
    /// object for `ukm_recorder`, and returns the receiver that keeps the pipe
    /// open. See the module documentation for the ownership.
    pub fn create(
        ukm_recorder: &Rc<dyn UkmRecorder>,
        receiver: PendingReceiver<dyn Mojom>,
    ) -> Receiver<dyn Mojom> {
        let target: Rc<dyn Mojom> = Rc::new(Self::new(ukm_recorder));
        receiver.bind(target)
    }
}

impl Mojom for UkmRecorderInterface {
    /// `UkmRecorderInterface::AddEntry`.
    fn add_entry(&self, entry: UkmEntry) {
        if let Some(recorder) = self.ukm_recorder.upgrade() {
            recorder.add_entry(Box::new(entry));
        }
    }

    /// `UkmRecorderInterface::UpdateSourceURL`. The URL is parsed, as `GURL(url)`.
    fn update_source_url(&self, source_id: i64, url: String) {
        if let Some(recorder) = self.ukm_recorder.upgrade() {
            recorder.update_source_url(source_id, &gurl(&url));
        }
    }
}
