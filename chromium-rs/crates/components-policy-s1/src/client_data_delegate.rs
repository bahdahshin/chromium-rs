// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Sets platform-specific fields in the requests to the device management
//! server.
//!
//! Ports `components/policy/core/common/cloud/client_data_delegate.h`.

use chromium_proto::components::policy::proto::device_management_backend::RegisterBrowserRequest;

/// Sets platform-specific fields in request protos for the DMServer.
pub trait ClientDataDelegate {
    /// Fills in the platform-specific fields of `request`, then runs `callback`
    /// once the fields are set.
    fn fill_register_browser_request(
        &self,
        request: &mut RegisterBrowserRequest,
        callback: Box<dyn FnOnce()>,
    );
}
