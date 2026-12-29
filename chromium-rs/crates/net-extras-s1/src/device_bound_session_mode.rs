// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net::DeviceBoundSessionMode` from `net/url_request/device_bound_session_mode.h`.

/// How device-bound session (DBSC) processing applies to a request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DeviceBoundSessionMode {
    /// Default behavior: DBSC processing is enabled, and requests may be
    /// deferred if a session refresh is required.
    #[default]
    Allowed,
    /// DBSC processing is enabled, but requests bypass deferral checks. This
    /// is for internal refresh requests, to prevent deadlocks.
    BypassDeferral,
    /// DBSC processing is disabled for this request.
    Disabled,
}
