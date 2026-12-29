// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/named_mojo_ipc_server/endpoint_options.{h,cc}`, for
//! Linux.
//!
//! The Windows constructor and the Windows fields (`security_descriptor`,
//! `include_peer_process_info` and `pipe_name_type`) are not ported.

use std::rc::Rc;

use crate::connection_info::ConnectionInfo;

/// `EndpointOptions::MessagePipeId`: a message pipe id, a number or a string.
///
/// The C++ `std::variant<std::monostate, uint64_t, std::string>` has the
/// `std::monostate` alternative for `kUseIsolatedConnection`, which is
/// [`MessagePipeId::UseIsolatedConnection`] here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum MessagePipeId {
    /// `kUseIsolatedConnection` (DEPRECATED): the client connects with an
    /// isolated connection instead of a message pipe id.
    #[default]
    UseIsolatedConnection,
    /// A numeric message pipe id.
    Number(u64),
    /// A string message pipe id.
    Name(String),
}

/// `MOJO_SEND_INVITATION_FLAG_NONE` of `mojo/public/c/system/invitation.h`.
pub const MOJO_SEND_INVITATION_FLAG_NONE: u32 = 0;

/// `EndpointOptions::SendInvitationFlagsCallback`: chooses the extra flags
/// for the invitation to one client. Runs on the server's sequence.
pub type SendInvitationFlagsCallback = Rc<dyn Fn(&ConnectionInfo) -> u32>;

/// `named_mojo_ipc_server::EndpointOptions`: how a named Mojo IPC server
/// listens.
#[derive(Clone)]
pub struct EndpointOptions {
    /// The server name to start the named platform channel with. Must not be
    /// empty.
    pub server_name: String,
    /// The message pipe id, which the client must pass to `ExtractMessagePipe`.
    pub message_pipe_id: MessagePipeId,
    /// Extra flags added when sending the outgoing invitation.
    pub extra_send_invitation_flags: u32,
    /// If set, called for each client that passed validation, to choose the
    /// flags of its invitation in place of `extra_send_invitation_flags`. This
    /// lets a server declare only some callers untrusted.
    pub send_invitation_flags_callback: Option<SendInvitationFlagsCallback>,
    /// Iff true, clients running as a different user from the server are
    /// rejected. The C++ default is true.
    pub require_same_peer_user: bool,
}

impl Default for EndpointOptions {
    /// `EndpointOptions()`: the C++ default member values, including
    /// `require_same_peer_user = true`.
    fn default() -> Self {
        Self {
            server_name: String::new(),
            message_pipe_id: MessagePipeId::UseIsolatedConnection,
            extra_send_invitation_flags: MOJO_SEND_INVITATION_FLAG_NONE,
            send_invitation_flags_callback: None,
            require_same_peer_user: true,
        }
    }
}

impl EndpointOptions {
    /// `EndpointOptions(server_name, message_pipe_id)`: with no extra flags.
    pub fn new(server_name: &str, message_pipe_id: MessagePipeId) -> Self {
        Self::with_flags(server_name, message_pipe_id, MOJO_SEND_INVITATION_FLAG_NONE)
    }

    /// `EndpointOptions(server_name, message_pipe_id, extra_send_invitation_flags)`.
    pub fn with_flags(
        server_name: &str,
        message_pipe_id: MessagePipeId,
        extra_send_invitation_flags: u32,
    ) -> Self {
        Self {
            server_name: server_name.to_string(),
            message_pipe_id,
            extra_send_invitation_flags,
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_cpp_members() {
        let options = EndpointOptions::default();
        assert!(options.server_name.is_empty());
        assert_eq!(
            options.message_pipe_id,
            MessagePipeId::UseIsolatedConnection
        );
        assert_eq!(options.extra_send_invitation_flags, 0);
        assert!(options.send_invitation_flags_callback.is_none());
        assert!(options.require_same_peer_user);
    }

    #[test]
    fn constructors_keep_the_given_values() {
        let options = EndpointOptions::with_flags("name", MessagePipeId::Number(7), 2);
        assert_eq!(options.server_name, "name");
        assert_eq!(options.message_pipe_id, MessagePipeId::Number(7));
        assert_eq!(options.extra_send_invitation_flags, 2);
        assert!(options.require_same_peer_user);
        let plain = EndpointOptions::new("x", MessagePipeId::Name("pipe".to_string()));
        assert_eq!(
            plain.extra_send_invitation_flags,
            MOJO_SEND_INVITATION_FLAG_NONE
        );
    }

    #[test]
    fn the_flags_callback_is_shared_by_copies() {
        let options = EndpointOptions {
            send_invitation_flags_callback: Some(Rc::new(
                |info: &ConnectionInfo| {
                    if info.pid == 1 {
                        2
                    } else {
                        0
                    }
                },
            )),
            ..EndpointOptions::default()
        };
        let copy = options.clone();
        let callback = copy.send_invitation_flags_callback.as_ref();
        let info = ConnectionInfo {
            pid: 1,
            ..ConnectionInfo::default()
        };
        assert_eq!(callback.map(|f| f(&info)), Some(2));
    }
}
