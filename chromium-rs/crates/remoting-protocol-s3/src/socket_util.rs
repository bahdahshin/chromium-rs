// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/socket_util.h` and `remoting/protocol/socket_util.cc`.

use net_base_s2::net_error_list::{
    Error, ERR_ACCESS_DENIED, ERR_ADDRESS_INVALID, ERR_ADDRESS_UNREACHABLE, ERR_CONNECTION_RESET,
    ERR_OUT_OF_MEMORY,
};

/// What to do after `sendto()` returns an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SocketErrorAction {
    /// `SOCKET_ERROR_ACTION_FAIL`.
    Fail,
    /// `SOCKET_ERROR_ACTION_IGNORE`.
    Ignore,
    /// `SOCKET_ERROR_ACTION_RETRY`.
    Retry,
}

/// Returns what to do with `error` from `sendto()`.
///
/// `Retry` means `sendto()` should be called again for the same packet.
pub fn get_socket_error_action(error: Error) -> SocketErrorAction {
    match error {
        // UDP is connectionless, so we may receive ICMP unreachable or reset errors
        // for previous sends to different addresses.
        ERR_ADDRESS_UNREACHABLE | ERR_CONNECTION_RESET => SocketErrorAction::Retry,
        // Target address is invalid. The socket is still usable for different
        // target addresses and the error can be ignored.
        ERR_ADDRESS_INVALID => SocketErrorAction::Ignore,
        // May be returned when the packet is blocked by local firewall. The firewall
        // may still allow us to send to other addresses, so ignore the error for this
        // particular send.
        ERR_ACCESS_DENIED => SocketErrorAction::Ignore,
        // Indicates that the buffer in the network adapter is full, so drop this
        // packet and assume the socket is still usable.
        ERR_OUT_OF_MEMORY => SocketErrorAction::Ignore,
        _ => SocketErrorAction::Fail,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s2::net_error_list::ERR_FAILED;

    #[test]
    fn get_socket_error_action_maps_errors() {
        assert_eq!(
            get_socket_error_action(ERR_ADDRESS_UNREACHABLE),
            SocketErrorAction::Retry
        );
        assert_eq!(
            get_socket_error_action(ERR_CONNECTION_RESET),
            SocketErrorAction::Retry
        );
        assert_eq!(
            get_socket_error_action(ERR_ADDRESS_INVALID),
            SocketErrorAction::Ignore
        );
        assert_eq!(
            get_socket_error_action(ERR_ACCESS_DENIED),
            SocketErrorAction::Ignore
        );
        assert_eq!(
            get_socket_error_action(ERR_OUT_OF_MEMORY),
            SocketErrorAction::Ignore
        );
        assert_eq!(get_socket_error_action(ERR_FAILED), SocketErrorAction::Fail);
    }
}
