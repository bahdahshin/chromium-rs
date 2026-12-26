// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/dbus/fwupd/fwupd_request.h` and `.cc`.

/// `FwupdRequest`: a request that fwupd sends to the user.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FwupdRequest {
    /// The id of the request. It corresponds to the values of `fwupd-request.h`.
    pub id: u32,
    /// The kind of the request. It corresponds to the values of `fwupd-request.h`.
    pub kind: u32,
}

impl FwupdRequest {
    /// `FwupdRequest(uint32_t id, uint32_t kind)`.
    pub fn new(id: u32, kind: u32) -> Self {
        Self { id, kind }
    }
}
