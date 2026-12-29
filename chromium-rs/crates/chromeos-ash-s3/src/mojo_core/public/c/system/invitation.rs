// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/public/c/system/invitation.h`.
//!
//! The constants and the structs are ported. The pointer fields of the C
//! structs are slices or `Option`s, and the C callbacks are function pointers.
//! The functions are the trait [`InvitationFunctions`], which the core
//! implements.

use chromeos_ash_s1::mojo_types::{MojoHandle, MojoResult};

use super::platform_handle::MojoPlatformHandle;

/// `MojoProcessErrorFlags`.
pub type MojoProcessErrorFlags = u32;
/// `MOJO_LEGACY_PROCESS_ERROR_FLAG_NONE`.
pub const MOJO_LEGACY_PROCESS_ERROR_FLAG_NONE: MojoProcessErrorFlags = 0;
/// `MOJO_LEGACY_PROCESS_ERROR_FLAG_DISCONNECTED`.
pub const MOJO_LEGACY_PROCESS_ERROR_FLAG_DISCONNECTED: MojoProcessErrorFlags = 1;

/// `struct MojoProcessErrorDetails`: the details of an error on a connection.
/// The message is bytes, which the C `error_message` and
/// `error_message_length` give.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MojoProcessErrorDetails<'a> {
    /// `struct_size`.
    pub struct_size: u32,
    /// `error_message`, with `error_message_length` bytes.
    pub error_message: &'a [u8],
    /// `flags`.
    pub flags: MojoProcessErrorFlags,
}

/// `struct MojoInvitationTransportEndpoint`: one endpoint of a platform
/// transport. The number of platform handles is the length of the slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MojoInvitationTransportEndpoint<'a> {
    /// `struct_size`.
    pub struct_size: u32,
    /// `type`.
    pub transport_type: MojoInvitationTransportType,
    /// `platform_handles`, with `num_platform_handles` entries.
    pub platform_handles: &'a [MojoPlatformHandle],
}

/// `struct MojoSendInvitationOptions`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MojoSendInvitationOptions<'a> {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoSendInvitationFlags,
    /// `isolated_connection_name`, with `isolated_connection_name_length` bytes.
    pub isolated_connection_name: &'a [u8],
}

/// `MojoProcessErrorHandler`: called with the context of an invitation and the
/// details of the error.
pub type MojoProcessErrorHandler = fn(context: usize, details: &MojoProcessErrorDetails<'_>);

/// `MojoDefaultProcessErrorHandler`: called with the details of the error.
pub type MojoDefaultProcessErrorHandler = fn(details: &MojoProcessErrorDetails<'_>);

/// `struct MojoPlatformProcessHandle`: a process handle that is not owned.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoPlatformProcessHandle {
    /// `struct_size`.
    pub struct_size: u32,
    /// `value`: the process handle.
    pub value: u64,
}

/// `MojoInvitationTransportType`.
pub type MojoInvitationTransportType = u32;
/// `MOJO_LEGACY_INVITATION_TRANSPORT_TYPE_CHANNEL`.
pub const MOJO_LEGACY_INVITATION_TRANSPORT_TYPE_CHANNEL: MojoInvitationTransportType = 0;
/// `MOJO_LEGACY_INVITATION_TRANSPORT_TYPE_CHANNEL_SERVER`.
pub const MOJO_LEGACY_INVITATION_TRANSPORT_TYPE_CHANNEL_SERVER: MojoInvitationTransportType = 1;
/// `MOJO_LEGACY_INVITATION_TRANSPORT_TYPE_CHANNEL_ASYNC`.
pub const MOJO_LEGACY_INVITATION_TRANSPORT_TYPE_CHANNEL_ASYNC: MojoInvitationTransportType = 2;

/// `MojoCreateInvitationFlags`.
pub type MojoCreateInvitationFlags = u32;
/// `MOJO_LEGACY_CREATE_INVITATION_FLAG_NONE`.
pub const MOJO_LEGACY_CREATE_INVITATION_FLAG_NONE: MojoCreateInvitationFlags = 0;

/// `struct MojoCreateInvitationOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoCreateInvitationOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoCreateInvitationFlags,
}

/// `MojoAttachMessagePipeToInvitationFlags`.
pub type MojoAttachMessagePipeToInvitationFlags = u32;
/// `MOJO_LEGACY_ATTACH_MESSAGE_PIPE_TO_INVITATION_FLAG_NONE`.
pub const MOJO_LEGACY_ATTACH_MESSAGE_PIPE_TO_INVITATION_FLAG_NONE:
    MojoAttachMessagePipeToInvitationFlags = 0;

/// `struct MojoAttachMessagePipeToInvitationOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoAttachMessagePipeToInvitationOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoAttachMessagePipeToInvitationFlags,
}

/// `MojoExtractMessagePipeFromInvitationFlags`.
pub type MojoExtractMessagePipeFromInvitationFlags = u32;
/// `MOJO_LEGACY_EXTRACT_MESSAGE_PIPE_FROM_INVITATION_FLAG_NONE`.
pub const MOJO_LEGACY_EXTRACT_MESSAGE_PIPE_FROM_INVITATION_FLAG_NONE:
    MojoExtractMessagePipeFromInvitationFlags = 0;

/// `struct MojoExtractMessagePipeFromInvitationOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoExtractMessagePipeFromInvitationOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoExtractMessagePipeFromInvitationFlags,
}

/// `MojoSendInvitationFlags`.
pub type MojoSendInvitationFlags = u32;
/// `MOJO_LEGACY_SEND_INVITATION_FLAG_NONE`.
pub const MOJO_LEGACY_SEND_INVITATION_FLAG_NONE: MojoSendInvitationFlags = 0;
/// `MOJO_LEGACY_SEND_INVITATION_FLAG_ISOLATED`.
pub const MOJO_LEGACY_SEND_INVITATION_FLAG_ISOLATED: MojoSendInvitationFlags = 1;
/// `MOJO_LEGACY_SEND_INVITATION_FLAG_UNTRUSTED_PROCESS`.
pub const MOJO_LEGACY_SEND_INVITATION_FLAG_UNTRUSTED_PROCESS: MojoSendInvitationFlags = 2;
/// `MOJO_LEGACY_SEND_INVITATION_FLAG_ELEVATED`.
pub const MOJO_LEGACY_SEND_INVITATION_FLAG_ELEVATED: MojoSendInvitationFlags = 4;
/// `MOJO_LEGACY_SEND_INVITATION_FLAG_SHARE_BROKER`.
pub const MOJO_LEGACY_SEND_INVITATION_FLAG_SHARE_BROKER: MojoSendInvitationFlags = 8;

/// `MojoAcceptInvitationFlags`.
pub type MojoAcceptInvitationFlags = u32;
/// `MOJO_LEGACY_ACCEPT_INVITATION_FLAG_NONE`.
pub const MOJO_LEGACY_ACCEPT_INVITATION_FLAG_NONE: MojoAcceptInvitationFlags = 0;
/// `MOJO_LEGACY_ACCEPT_INVITATION_FLAG_ISOLATED`.
pub const MOJO_LEGACY_ACCEPT_INVITATION_FLAG_ISOLATED: MojoAcceptInvitationFlags = 1;
/// `MOJO_LEGACY_ACCEPT_INVITATION_FLAG_LEAK_TRANSPORT_ENDPOINT`.
pub const MOJO_LEGACY_ACCEPT_INVITATION_FLAG_LEAK_TRANSPORT_ENDPOINT: MojoAcceptInvitationFlags = 2;
/// `MOJO_LEGACY_ACCEPT_INVITATION_FLAG_ELEVATED`.
pub const MOJO_LEGACY_ACCEPT_INVITATION_FLAG_ELEVATED: MojoAcceptInvitationFlags = 4;
/// `MOJO_LEGACY_ACCEPT_INVITATION_FLAG_INHERIT_BROKER`.
pub const MOJO_LEGACY_ACCEPT_INVITATION_FLAG_INHERIT_BROKER: MojoAcceptInvitationFlags = 8;

/// `struct MojoAcceptInvitationOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoAcceptInvitationOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoAcceptInvitationFlags,
}

/// `MojoSetDefaultProcessErrorHandlerFlags`.
pub type MojoSetDefaultProcessErrorHandlerFlags = u32;
/// `MOJO_LEGACY_SET_DEFAULT_PROCESS_ERROR_HANDLER_FLAG_NONE`.
pub const MOJO_LEGACY_SET_DEFAULT_PROCESS_ERROR_HANDLER_FLAG_NONE:
    MojoSetDefaultProcessErrorHandlerFlags = 0;

/// `struct MojoSetDefaultProcessErrorHandlerOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoSetDefaultProcessErrorHandlerOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoSetDefaultProcessErrorHandlerFlags,
}

/// The `Mojo*` invitation functions. The core implements them. A null options
/// pointer is `None`.
pub trait InvitationFunctions {
    /// `MojoCreateInvitation`.
    fn mojo_create_invitation(
        &self,
        options: Option<&MojoCreateInvitationOptions>,
    ) -> Result<MojoHandle, MojoResult>;

    /// `MojoAttachMessagePipeToInvitation`. The name is bytes.
    fn mojo_attach_message_pipe_to_invitation(
        &self,
        invitation_handle: MojoHandle,
        name: &[u8],
        options: Option<&MojoAttachMessagePipeToInvitationOptions>,
    ) -> Result<MojoHandle, MojoResult>;

    /// `MojoExtractMessagePipeFromInvitation`. The name is bytes.
    fn mojo_extract_message_pipe_from_invitation(
        &self,
        invitation_handle: MojoHandle,
        name: &[u8],
        options: Option<&MojoExtractMessagePipeFromInvitationOptions>,
    ) -> Result<MojoHandle, MojoResult>;

    /// `MojoSendInvitation`: sends the invitation on the transport endpoint.
    /// `error_handler` is called for errors on the connection to the invitee.
    fn mojo_send_invitation(
        &self,
        invitation_handle: MojoHandle,
        process_handle: &MojoPlatformProcessHandle,
        transport_endpoint: &MojoInvitationTransportEndpoint<'_>,
        error_handler: MojoProcessErrorHandler,
        error_handler_context: usize,
        options: Option<&MojoSendInvitationOptions<'_>>,
    ) -> Result<(), MojoResult>;

    /// `MojoAcceptInvitation`: returns the handle of the accepted invitation.
    fn mojo_accept_invitation(
        &self,
        transport_endpoint: &MojoInvitationTransportEndpoint<'_>,
        options: Option<&MojoAcceptInvitationOptions>,
    ) -> Result<MojoHandle, MojoResult>;

    /// `MojoSetDefaultProcessErrorHandler`. A `None` handler removes the
    /// registered handler.
    fn mojo_set_default_process_error_handler(
        &self,
        handler: Option<MojoDefaultProcessErrorHandler>,
        options: Option<&MojoSetDefaultProcessErrorHandlerOptions>,
    ) -> Result<(), MojoResult>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record_error(context: usize, details: &MojoProcessErrorDetails<'_>) {
        assert_eq!(context, 7);
        assert_eq!(details.error_message, b"bad message");
        assert_eq!(details.flags, MOJO_LEGACY_PROCESS_ERROR_FLAG_DISCONNECTED);
    }

    #[test]
    fn endpoint_counts_its_handles() {
        let handles = [MojoPlatformHandle::default(), MojoPlatformHandle::default()];
        let endpoint = MojoInvitationTransportEndpoint {
            struct_size: 24,
            transport_type: MOJO_LEGACY_INVITATION_TRANSPORT_TYPE_CHANNEL,
            platform_handles: &handles,
        };
        assert_eq!(endpoint.platform_handles.len(), 2);
        assert_eq!(endpoint.transport_type, 0);
    }

    #[test]
    fn error_handler_receives_context_and_details() {
        let handler: MojoProcessErrorHandler = record_error;
        let details = MojoProcessErrorDetails {
            struct_size: 24,
            error_message: b"bad message",
            flags: MOJO_LEGACY_PROCESS_ERROR_FLAG_DISCONNECTED,
        };
        handler(7, &details);
    }
}
