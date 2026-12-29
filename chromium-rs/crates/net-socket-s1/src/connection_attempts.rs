// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/connection_attempts.h`.

use net_base_s2::ip_endpoint::IPEndPoint;

/// One connection attempt made by the socket layer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectionAttempt {
    /// Address and port the socket layer attempted to connect to.
    pub endpoint: IPEndPoint,
    /// Net error indicating the result of that attempt.
    pub result: i32,
}

impl ConnectionAttempt {
    /// Creates an attempt for `endpoint` with the net error `result`.
    pub fn new(endpoint: IPEndPoint, result: i32) -> Self {
        Self { endpoint, result }
    }
}

/// The attempts made by a socket, in order.
pub type ConnectionAttempts = Vec<ConnectionAttempt>;
