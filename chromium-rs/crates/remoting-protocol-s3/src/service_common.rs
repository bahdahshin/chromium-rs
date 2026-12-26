// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/proto/service_common.h`: the structs that the service
//! messages share. The C++ file is a header only.

/// `TachyonAccountInfoStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TachyonAccountInfoStruct {
    pub account_id: String,
    pub registration_id: String,
}

/// `OperatingSystemInfoStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OperatingSystemInfoStruct {
    pub name: String,
    pub version: String,
}
