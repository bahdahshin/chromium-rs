// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/heartbeat_service_client.{h,cc}`.

use chromium_base::time::TimeDelta;
use remoting_base_s1::http_status::HttpStatus;

/// `HeartbeatServiceClient::HeartbeatResponseCallback`.
///
/// The `HttpStatus` is valid for every invocation. The other arguments must be
/// checked, since they are not set for every API.
pub type HeartbeatResponseCallback =
    Box<dyn FnOnce(&HttpStatus, Option<TimeDelta>, String, Option<bool>, Option<bool>)>;

/// Interface that the `HeartbeatSender` uses to target a specific backend API,
/// hiding the details of that API.
pub trait HeartbeatServiceClient {
    /// Updates a set of attributes for the directory based on the arguments, and
    /// on inherent properties (such as the host version) when
    /// `is_initial_heartbeat` is set.
    fn send_full_heartbeat(
        &mut self,
        is_initial_heartbeat: bool,
        signaling_id: Option<String>,
        offline_reason: Option<String>,
        callback: HeartbeatResponseCallback,
    );

    /// Updates the last seen time for the directory.
    fn send_lite_heartbeat(&mut self, callback: HeartbeatResponseCallback);

    /// Cancels any pending service requests.
    fn cancel_pending_requests(&mut self);
}

/// `HeartbeatServiceClient::OnError`: the common error handler for all
/// heartbeat service clients. Only call it when the status of a heartbeat is an
/// error.
///
/// # Panics
///
/// Panics if `status` is ok (`CHECK`).
pub fn on_error(callback: HeartbeatResponseCallback, status: &HttpStatus) {
    assert!(!status.ok());
    callback(status, None, String::new(), None, None);
}
