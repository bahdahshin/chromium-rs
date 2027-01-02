// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/management_disclosure_client.h` and `.cc`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::singleton;

/// `ash::ManagementDisclosureClient`.
pub trait ManagementDisclosureClient {
    /// Retrieves the list of device policy disclosures, so that they can be
    /// shown on the login and lock screen.
    fn get_disclosures(&self) -> Vec<String>;
}

thread_local! {
    static CLIENT: RefCell<Option<Weak<dyn ManagementDisclosureClient>>> = const { RefCell::new(None) };
}

/// `ManagementDisclosureClient::ManagementDisclosureClient()`: makes `client`
/// the global one. Nothing reads the slot, as in the C++ code.
pub fn set_client(client: &Rc<dyn ManagementDisclosureClient>) {
    let registered = singleton::register(&CLIENT, client);
    debug_assert!(registered, "ManagementDisclosureClient: a client exists");
}
