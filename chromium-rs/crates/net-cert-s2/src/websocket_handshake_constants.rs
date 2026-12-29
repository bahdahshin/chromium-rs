// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/websockets/websocket_handshake_constants.h`.

/// The HTTP version of the handshake.
pub const HTTP_PROTOCOL_VERSION: &str = "HTTP/1.1";
/// The length of the random challenge in bytes.
pub const RAW_CHALLENGE_LENGTH: usize = 16;
pub const SEC_WEBSOCKET_PROTOCOL: &str = "Sec-WebSocket-Protocol";
pub const SEC_WEBSOCKET_EXTENSIONS: &str = "Sec-WebSocket-Extensions";
pub const SEC_WEBSOCKET_KEY: &str = "Sec-WebSocket-Key";
pub const SEC_WEBSOCKET_ACCEPT: &str = "Sec-WebSocket-Accept";
pub const SEC_WEBSOCKET_VERSION: &str = "Sec-WebSocket-Version";
/// The WebSocket protocol version that is supported.
pub const SUPPORTED_VERSION: &str = "13";
pub const UPGRADE: &str = "Upgrade";
/// The GUID that is appended to the key in the accept hash.
pub const WEB_SOCKET_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
pub const WEB_SOCKET_LOWERCASE: &str = "websocket";
