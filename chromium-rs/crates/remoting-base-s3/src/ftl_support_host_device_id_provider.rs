// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/signaling/ftl_support_host_device_id_provider.h` and
//! `.cc`.
//!
//! The port is in `remoting-host-s3`, which this crate depends on, and it is
//! re-exported here rather than written twice.

pub use remoting_host_s3::signaling::ftl_support_host_device_id_provider::FtlSupportHostDeviceIdProvider;
