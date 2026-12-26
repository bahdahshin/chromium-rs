// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/proto/remote_support_service.h` and
//! `remoting/proto/remote_support_service.cc`. The C++ .cc file only holds the
//! constructors and destructors, which Rust gives by default.

use crate::service_common::{OperatingSystemInfoStruct, TachyonAccountInfoStruct};

/// `RemoteSupportHostStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteSupportHostStruct {
    pub public_key: String,
    pub version: String,
    pub authorized_helper_email: String,
    pub tachyon_account_info: TachyonAccountInfoStruct,
    pub operating_system_info: OperatingSystemInfoStruct,
}
