// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/service/device_statistics_request.h`.

use chromium_proto::components::sync::protocol::sync_entity::SyncEntity;

/// `DeviceStatisticsRequest::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceStatisticsRequestState {
    NotStarted,
    InProgress,
    Complete,
    Failed,
}

/// `DeviceStatisticsRequest`.
pub trait DeviceStatisticsRequest {
    /// `Start`: begins the request. Called only once. `callback` runs when the
    /// request completes, that is when the state is complete or failed. If the
    /// request is dropped before it completes, the callback does not run.
    fn start(&mut self, callback: Box<dyn FnOnce()>);

    /// `GetState`.
    fn get_state(&self) -> DeviceStatisticsRequestState;

    /// `GetResults`.
    fn get_results(&self) -> &[SyncEntity];
}
