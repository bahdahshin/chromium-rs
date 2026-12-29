// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/public/service_proxy.h` and `.cc`.
//!
//! [`ServiceProxy`] is a helper that exposes the internals of the segmentation
//! service to a logging component and to a debug UI. The C++ class has only
//! pure virtual methods, so it is a trait. The C++ observer is
//! [`ServiceProxyObserver`]; observers are held as `Rc` by the caller, as
//! `base::ObserverList` holds them.

use std::rc::Rc;

use chromium_base::time::Time;

pub use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;

/// `ServiceProxy::SegmentStatus`: the status of one segment.
#[derive(Clone, Debug, PartialEq)]
pub struct SegmentStatus {
    pub segment_id: SegmentId,
    pub segment_metadata: String,
    pub prediction_result: String,
    pub prediction_timestamp: Time,
    pub can_execute_segment: bool,
}

impl SegmentStatus {
    /// The C++ constructor, which takes its arguments in this order.
    pub fn new(
        segment_id: SegmentId,
        segment_metadata: &str,
        prediction_result: &str,
        prediction_timestamp: Time,
        can_execute_segment: bool,
    ) -> Self {
        Self {
            segment_id,
            segment_metadata: segment_metadata.to_owned(),
            prediction_result: prediction_result.to_owned(),
            prediction_timestamp,
            can_execute_segment,
        }
    }
}

/// `ServiceProxy::ClientInfo`: information about a client of the segmentation
/// platform. Its copy is the derived `Clone`, and its destructor is the default
/// one.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ClientInfo {
    pub segmentation_key: String,
    pub selected_segment: Option<SegmentId>,
    pub segment_status: Vec<SegmentStatus>,
}

impl ClientInfo {
    /// The C++ constructor. `segment_status` starts empty.
    pub fn new(segmentation_key: &str, selected_segment: Option<SegmentId>) -> Self {
        Self {
            segmentation_key: segmentation_key.to_owned(),
            selected_segment,
            segment_status: Vec::new(),
        }
    }
}

/// `ServiceProxy::Observer`. Both methods do nothing by default, as in C++.
pub trait ServiceProxyObserver {
    /// Called whenever the service status changes.
    fn on_service_status_changed(&self, _is_initialized: bool, _status_flag: i32) {}

    /// Called with the information about the clients.
    fn on_client_info_available(&self, _config_info: &[ClientInfo]) {}
}

/// `ServiceProxy`: exposes the internals of the segmentation service.
pub trait ServiceProxy {
    /// `AddObserver`.
    fn add_observer(&mut self, observer: &Rc<dyn ServiceProxyObserver>);

    /// `RemoveObserver`.
    fn remove_observer(&mut self, observer: &Rc<dyn ServiceProxyObserver>);

    /// Returns the current status of the segmentation service.
    fn get_service_status(&mut self);

    /// Executes the segment `segment_id`.
    fn execute_model(&mut self, segment_id: SegmentId);

    /// Overwrites the result of the segment `segment_id`. This triggers a new
    /// round of segment selection, and it updates the existing result in the
    /// prefs.
    fn overwrite_result(&mut self, segment_id: SegmentId, result: f32);

    /// Sets the selected segment of the configuration `segmentation_key`.
    fn set_selected_segment(&mut self, segmentation_key: &str, segment_id: SegmentId);
}
