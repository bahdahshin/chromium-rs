// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/policy/client_data_delegate_desktop.h` and `.cc`.
//!
//! Sets the desktop-specific fields of the request protos for the DMServer.

use chromium_proto::components::policy::proto::device_management_backend::RegisterBrowserRequest;
use components_password_manager_s6::cloud_policy_util::{
    get_browser_device_identifier, get_os_platform, get_os_version,
};
use components_policy_s1::client_data_delegate::ClientDataDelegate;

/// `ClientDataDelegateDesktop`: sets the OS platform, the OS version and the
/// browser device identifier of a `RegisterBrowserRequest`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ClientDataDelegateDesktop;

impl ClientDataDelegate for ClientDataDelegateDesktop {
    fn fill_register_browser_request(
        &self,
        request: &mut RegisterBrowserRequest,
        callback: Box<dyn FnOnce()>,
    ) {
        request.os_platform = Some(get_os_platform());
        request.os_version = Some(get_os_version());
        request.browser_device_identifier = Some(*get_browser_device_identifier());
        callback();
    }
}

#[cfg(test)]
#[path = "client_data_delegate_desktop_tests.rs"]
mod tests;
