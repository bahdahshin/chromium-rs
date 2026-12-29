// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/proto/network_traversal_service.h` and
//! `remoting/proto/network_traversal_service.cc`. The C++ .cc file only holds the
//! constructors and destructors of the structs, which Rust gives by default.

use chromium_base::time::TimeDelta;

/// `StunServerStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StunServerStruct {
    pub urls: Vec<String>,
}

/// `TurnServerStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TurnServerStruct {
    pub urls: Vec<String>,
    pub username: String,
    pub credential: String,
    pub max_rate_kbps: Option<i64>,
}

/// `GenerateIceConfigResponseStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GenerateIceConfigResponseStruct {
    pub lifetime_duration: TimeDelta,
    pub stun_servers: Vec<StunServerStruct>,
    pub turn_servers: Vec<TurnServerStruct>,
}
