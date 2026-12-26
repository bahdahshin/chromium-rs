// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/signaling/ftl_device_id_provider.h`.

use chromium_proto::remoting::proto::ftl::v1::ftl_messages::DeviceId;

/// Gives the device ID that is used to sign in to FTL.
pub trait FtlDeviceIdProvider {
    /// Gets the device ID. The implementation stores the ID and reuses it.
    ///
    /// Implementations should consider a prefix for the ID, such as
    /// `crd-win-host-`.
    fn get_device_id(&mut self) -> DeviceId;
}
