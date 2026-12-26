// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A server connection manager that answers requests with a loopback server.
//!
//! Port of `loopback_connection_manager.h` and `.cc`. The C++ class derives
//! from `ServerConnectionManager`, which is not ported. [`HttpResponse`] and
//! [`ServerStatus`] are the parts of its response type that this class sets.

use std::path::PathBuf;

use chromium_proto::components::sync::protocol::sync::ClientToServerMessage;
use chromium_proto::components::sync::protocol::sync::ClientToServerResponse;
use chromium_proto::wire::Message;
use net_http_s1::http_status_code::HttpStatusCode;

use crate::environment::LoopbackEnv;
use crate::loopback_server::LoopbackServer;

/// The `HttpResponse::server_status` values that this class sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerStatus {
    /// The server answered with HTTP 200.
    ServerConnectionOk,
    /// The server answered with another status code.
    SyncServerError,
}

/// The response of a POST to the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HttpResponse {
    pub http_status_code: HttpStatusCode,
    pub server_status: ServerStatus,
}

/// A connection manager whose server is a [`LoopbackServer`] in this process.
pub struct LoopbackConnectionManager {
    // The loopback server that will handle the requests locally.
    loopback_server: LoopbackServer,
}

impl LoopbackConnectionManager {
    /// The C++ constructor. The server keeps its state in `persistent_file`.
    pub fn new(persistent_file: PathBuf, env: Box<dyn LoopbackEnv>) -> Self {
        Self {
            loopback_server: LoopbackServer::new(persistent_file, env),
        }
    }

    /// `PostBuffer`: parses `buffer_in` as a ClientToServerMessage, and writes the
    /// serialized response to `buffer_out`. The access token of the C++ method
    /// is not used by the loopback server, so it is not a parameter here.
    ///
    /// A message that does not parse is handled as an empty message. The C++
    /// code keeps the fields that were read before the error, and DCHECKs.
    pub fn post_buffer(&mut self, buffer_in: &[u8], buffer_out: &mut Vec<u8>) -> HttpResponse {
        buffer_out.clear();
        let message = ClientToServerMessage::decode(buffer_in).unwrap_or_default();

        let mut client_to_server_response = ClientToServerResponse::default();
        let http_status_code = self
            .loopback_server
            .handle_command(&message, &mut client_to_server_response);
        if client_to_server_response.is_initialized() {
            *buffer_out = client_to_server_response.encode();
        }

        debug_assert!(http_status_code.0 >= 0);
        let server_status = if http_status_code != HttpStatusCode::HTTP_OK {
            ServerStatus::SyncServerError
        } else {
            ServerStatus::ServerConnectionOk
        };
        HttpResponse {
            http_status_code,
            server_status,
        }
    }
}
