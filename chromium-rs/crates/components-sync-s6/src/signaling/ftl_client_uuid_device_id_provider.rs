// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/signaling/ftl_client_uuid_device_id_provider.h` and `.cc`.
//!
//! The provider is already ported in `remoting-host-s3`, where the random
//! source is an argument. This file keeps the C++ constructor, which takes no
//! argument, and uses the system random source.

use chromium_base::token::SystemRandom;
use chromium_proto::remoting::proto::ftl::v1::ftl_messages::DeviceId;
use remoting_host_s3::signaling::ftl_client_uuid_device_id_provider as inner;
use remoting_host_s3::signaling::ftl_device_id_provider::FtlDeviceIdProvider;

/// A device ID provider that uses an ephemeral client UUID, generated on
/// construction.
pub struct FtlClientUuidDeviceIdProvider {
    inner: inner::FtlClientUuidDeviceIdProvider,
}

impl FtlClientUuidDeviceIdProvider {
    /// `FtlClientUuidDeviceIdProvider::FtlClientUuidDeviceIdProvider()`: a new
    /// random version 4 UUID, in lower case.
    pub fn new() -> Self {
        Self {
            inner: inner::FtlClientUuidDeviceIdProvider::new(&SystemRandom),
        }
    }
}

impl Default for FtlClientUuidDeviceIdProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl FtlDeviceIdProvider for FtlClientUuidDeviceIdProvider {
    /// `FtlClientUuidDeviceIdProvider::GetDeviceId()`.
    fn get_device_id(&mut self) -> DeviceId {
        self.inner.get_device_id()
    }
}
