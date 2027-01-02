// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `client_data_delegate_desktop.rs`, ported from
//! `client_data_delegate_desktop_unittest.cc`.

use super::*;
use components_password_manager_s6::cloud_policy_util::get_machine_name;

#[test]
fn fill_register_browser_request_browser_device_identifier() {
    let client_data_delegate = ClientDataDelegateDesktop;
    let mut request = RegisterBrowserRequest::default();
    client_data_delegate.fill_register_browser_request(&mut request, Box::new(|| {}));

    let expected_browser_device_identifier = get_browser_device_identifier();
    assert_eq!(
        request.browser_device_identifier().computer_name(),
        get_machine_name()
    );
    assert_eq!(
        request.browser_device_identifier().computer_name(),
        expected_browser_device_identifier.computer_name()
    );
    assert_eq!(
        request.browser_device_identifier().serial_number(),
        expected_browser_device_identifier.serial_number()
    );
}
