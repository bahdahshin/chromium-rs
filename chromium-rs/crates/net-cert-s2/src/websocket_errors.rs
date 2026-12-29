// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/websockets/websocket_errors.h` and
//! `net/websockets/websocket_errors.cc`.
//!
//! The C++ enum is not closed: any integer can be passed. So [`WebSocketError`]
//! keeps the integer, with the C++ values as associated constants.

use net_base_s2::net_error_list::{
    Error, ERR_CONNECTION_CLOSED, ERR_MSG_TOO_BIG, ERR_SSL_PROTOCOL_ERROR, ERR_UNEXPECTED,
    ERR_WS_PROTOCOL_ERROR, OK,
};

/// A WebSocket close code, `WebSocketError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WebSocketError(pub i32);

impl WebSocketError {
    pub const K_WEBSOCKET_NORMAL_CLOSURE: WebSocketError = WebSocketError(1000);
    pub const K_WEBSOCKET_ERROR_GOING_AWAY: WebSocketError = WebSocketError(1001);
    pub const K_WEBSOCKET_ERROR_PROTOCOL_ERROR: WebSocketError = WebSocketError(1002);
    pub const K_WEBSOCKET_ERROR_UNSUPPORTED_DATA: WebSocketError = WebSocketError(1003);
    pub const K_WEBSOCKET_ERROR_NO_STATUS_RECEIVED: WebSocketError = WebSocketError(1005);
    pub const K_WEBSOCKET_ERROR_ABNORMAL_CLOSURE: WebSocketError = WebSocketError(1006);
    pub const K_WEBSOCKET_ERROR_INVALID_FRAME_PAYLOAD_DATA: WebSocketError = WebSocketError(1007);
    pub const K_WEBSOCKET_ERROR_POLICY_VIOLATION: WebSocketError = WebSocketError(1008);
    pub const K_WEBSOCKET_ERROR_MESSAGE_TOO_BIG: WebSocketError = WebSocketError(1009);
    pub const K_WEBSOCKET_ERROR_MANDATORY_EXTENSION: WebSocketError = WebSocketError(1010);
    pub const K_WEBSOCKET_ERROR_INTERNAL_SERVER_ERROR: WebSocketError = WebSocketError(1011);
    pub const K_WEBSOCKET_ERROR_TLS_HANDSHAKE: WebSocketError = WebSocketError(1015);
    pub const K_WEBSOCKET_ERROR_PROTOCOL_RESERVED_MAX: WebSocketError = WebSocketError(2999);
    pub const K_WEBSOCKET_ERROR_REGISTERED_RESERVED_MIN: WebSocketError = WebSocketError(3000);
    pub const K_WEBSOCKET_ERROR_REGISTERED_RESERVED_MAX: WebSocketError = WebSocketError(3999);
    pub const K_WEBSOCKET_ERROR_PRIVATE_RESERVED_MIN: WebSocketError = WebSocketError(4000);
    pub const K_WEBSOCKET_ERROR_PRIVATE_RESERVED_MAX: WebSocketError = WebSocketError(4999);
}

/// Maps a WebSocket close code to a net error, `WebSocketErrorToNetError`.
pub fn websocket_error_to_net_error(error: WebSocketError) -> Error {
    match error {
        WebSocketError::K_WEBSOCKET_NORMAL_CLOSURE => OK,
        WebSocketError::K_WEBSOCKET_ERROR_GOING_AWAY
        | WebSocketError::K_WEBSOCKET_ERROR_PROTOCOL_ERROR
        | WebSocketError::K_WEBSOCKET_ERROR_UNSUPPORTED_DATA
        | WebSocketError::K_WEBSOCKET_ERROR_INVALID_FRAME_PAYLOAD_DATA
        | WebSocketError::K_WEBSOCKET_ERROR_POLICY_VIOLATION
        | WebSocketError::K_WEBSOCKET_ERROR_MANDATORY_EXTENSION
        | WebSocketError::K_WEBSOCKET_ERROR_INTERNAL_SERVER_ERROR => ERR_WS_PROTOCOL_ERROR,
        WebSocketError::K_WEBSOCKET_ERROR_NO_STATUS_RECEIVED
        | WebSocketError::K_WEBSOCKET_ERROR_ABNORMAL_CLOSURE => ERR_CONNECTION_CLOSED,
        WebSocketError::K_WEBSOCKET_ERROR_TLS_HANDSHAKE => ERR_SSL_PROTOCOL_ERROR,
        WebSocketError::K_WEBSOCKET_ERROR_MESSAGE_TOO_BIG => ERR_MSG_TOO_BIG,
        _ => ERR_UNEXPECTED,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_closure_is_ok() {
        assert_eq!(
            websocket_error_to_net_error(WebSocketError::K_WEBSOCKET_NORMAL_CLOSURE),
            OK
        );
    }

    #[test]
    fn protocol_errors_map_to_ws_protocol_error() {
        for code in [1001, 1002, 1003, 1007, 1008, 1010, 1011] {
            assert_eq!(
                websocket_error_to_net_error(WebSocketError(code)),
                ERR_WS_PROTOCOL_ERROR
            );
        }
    }

    #[test]
    fn closed_and_tls_and_size_errors() {
        assert_eq!(
            websocket_error_to_net_error(WebSocketError::K_WEBSOCKET_ERROR_NO_STATUS_RECEIVED),
            ERR_CONNECTION_CLOSED
        );
        assert_eq!(
            websocket_error_to_net_error(WebSocketError::K_WEBSOCKET_ERROR_ABNORMAL_CLOSURE),
            ERR_CONNECTION_CLOSED
        );
        assert_eq!(
            websocket_error_to_net_error(WebSocketError::K_WEBSOCKET_ERROR_TLS_HANDSHAKE),
            ERR_SSL_PROTOCOL_ERROR
        );
        assert_eq!(
            websocket_error_to_net_error(WebSocketError::K_WEBSOCKET_ERROR_MESSAGE_TOO_BIG),
            ERR_MSG_TOO_BIG
        );
    }

    #[test]
    fn other_codes_are_unexpected() {
        assert_eq!(
            websocket_error_to_net_error(WebSocketError(3000)),
            ERR_UNEXPECTED
        );
        assert_eq!(
            websocket_error_to_net_error(WebSocketError(0)),
            ERR_UNEXPECTED
        );
    }
}
