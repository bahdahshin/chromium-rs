// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/public/c/system/message_pipe.h`.
//!
//! The constants, the structs and the callback types are ported. The functions
//! that take and return plain values are the trait [`MessagePipeFunctions`].
//! `MojoAppendMessageData` and `MojoGetMessageData` are not ported, see the
//! crate documentation.

use chromeos_ash_s1::mojo_types::{MojoHandle, MojoResult};

/// `MojoMessageHandle`: `uintptr_t`.
pub type MojoMessageHandle = usize;
/// `MOJO_LEGACY_MESSAGE_HANDLE_INVALID`.
pub const MOJO_LEGACY_MESSAGE_HANDLE_INVALID: MojoMessageHandle = 0;

/// `MojoCreateMessagePipeFlags`.
pub type MojoCreateMessagePipeFlags = u32;
/// `MOJO_LEGACY_CREATE_MESSAGE_PIPE_FLAG_NONE`.
pub const MOJO_LEGACY_CREATE_MESSAGE_PIPE_FLAG_NONE: MojoCreateMessagePipeFlags = 0;

/// `struct MojoCreateMessagePipeOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoCreateMessagePipeOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoCreateMessagePipeFlags,
}

/// `MojoWriteMessageFlags`.
pub type MojoWriteMessageFlags = u32;
/// `MOJO_LEGACY_WRITE_MESSAGE_FLAG_NONE`.
pub const MOJO_LEGACY_WRITE_MESSAGE_FLAG_NONE: MojoWriteMessageFlags = 0;

/// `struct MojoWriteMessageOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoWriteMessageOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoWriteMessageFlags,
}

/// `MojoReadMessageFlags`.
pub type MojoReadMessageFlags = u32;
/// `MOJO_LEGACY_READ_MESSAGE_FLAG_NONE`.
pub const MOJO_LEGACY_READ_MESSAGE_FLAG_NONE: MojoReadMessageFlags = 0;

/// `struct MojoReadMessageOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoReadMessageOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoReadMessageFlags,
}

/// `MojoFuseMessagePipesFlags`.
pub type MojoFuseMessagePipesFlags = u32;
/// `MOJO_LEGACY_FUSE_MESSAGE_PIPES_FLAG_NONE`.
pub const MOJO_LEGACY_FUSE_MESSAGE_PIPES_FLAG_NONE: MojoFuseMessagePipesFlags = 0;

/// `struct MojoFuseMessagePipesOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoFuseMessagePipesOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoFuseMessagePipesFlags,
}

/// `MojoCreateMessageFlags`.
pub type MojoCreateMessageFlags = u32;
/// `MOJO_LEGACY_CREATE_MESSAGE_FLAG_NONE`.
pub const MOJO_LEGACY_CREATE_MESSAGE_FLAG_NONE: MojoCreateMessageFlags = 0;
/// `MOJO_LEGACY_CREATE_MESSAGE_FLAG_UNLIMITED_SIZE`.
pub const MOJO_LEGACY_CREATE_MESSAGE_FLAG_UNLIMITED_SIZE: MojoCreateMessageFlags = 1;

/// `struct MojoCreateMessageOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoCreateMessageOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoCreateMessageFlags,
}

/// `MojoSerializeMessageFlags`.
pub type MojoSerializeMessageFlags = u32;
/// `MOJO_LEGACY_SERIALIZE_MESSAGE_FLAG_NONE`.
pub const MOJO_LEGACY_SERIALIZE_MESSAGE_FLAG_NONE: MojoSerializeMessageFlags = 0;

/// `struct MojoSerializeMessageOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoSerializeMessageOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoSerializeMessageFlags,
}

/// `MojoAppendMessageDataFlags`.
pub type MojoAppendMessageDataFlags = u32;
/// `MOJO_LEGACY_APPEND_MESSAGE_DATA_FLAG_NONE`.
pub const MOJO_LEGACY_APPEND_MESSAGE_DATA_FLAG_NONE: MojoAppendMessageDataFlags = 0;
/// `MOJO_LEGACY_APPEND_MESSAGE_DATA_FLAG_COMMIT_SIZE`.
pub const MOJO_LEGACY_APPEND_MESSAGE_DATA_FLAG_COMMIT_SIZE: MojoAppendMessageDataFlags = 1;

/// `struct MojoAppendMessageDataOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoAppendMessageDataOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoAppendMessageDataFlags,
}

/// `MojoGetMessageDataFlags`.
pub type MojoGetMessageDataFlags = u32;
/// `MOJO_LEGACY_GET_MESSAGE_DATA_FLAG_NONE`.
pub const MOJO_LEGACY_GET_MESSAGE_DATA_FLAG_NONE: MojoGetMessageDataFlags = 0;
/// `MOJO_LEGACY_GET_MESSAGE_DATA_FLAG_IGNORE_HANDLES`.
pub const MOJO_LEGACY_GET_MESSAGE_DATA_FLAG_IGNORE_HANDLES: MojoGetMessageDataFlags = 1;

/// `struct MojoGetMessageDataOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoGetMessageDataOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoGetMessageDataFlags,
}

/// `MojoSetMessageContextFlags`.
pub type MojoSetMessageContextFlags = u32;
/// `MOJO_LEGACY_SET_MESSAGE_CONTEXT_FLAG_NONE`.
pub const MOJO_LEGACY_SET_MESSAGE_CONTEXT_FLAG_NONE: MojoSetMessageContextFlags = 0;

/// `struct MojoSetMessageContextOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoSetMessageContextOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoSetMessageContextFlags,
}

/// `MojoGetMessageContextFlags`.
pub type MojoGetMessageContextFlags = u32;
/// `MOJO_LEGACY_GET_MESSAGE_CONTEXT_FLAG_NONE`.
pub const MOJO_LEGACY_GET_MESSAGE_CONTEXT_FLAG_NONE: MojoGetMessageContextFlags = 0;

/// `struct MojoGetMessageContextOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoGetMessageContextOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoGetMessageContextFlags,
}

/// `MojoNotifyBadMessageFlags`.
pub type MojoNotifyBadMessageFlags = u32;
/// `MOJO_LEGACY_NOTIFY_BAD_MESSAGE_FLAG_NONE`.
pub const MOJO_LEGACY_NOTIFY_BAD_MESSAGE_FLAG_NONE: MojoNotifyBadMessageFlags = 0;

/// `struct MojoNotifyBadMessageOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoNotifyBadMessageOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoNotifyBadMessageFlags,
}

/// `MojoMessageContextSerializer`: called with the message and its context.
pub type MojoMessageContextSerializer = fn(message: MojoMessageHandle, context: usize);

/// `MojoMessageContextDestructor`: called with the context.
pub type MojoMessageContextDestructor = fn(context: usize);

/// The `Mojo*` message pipe and message functions that take and return plain
/// values. The core implements them. `MojoAppendMessageData` and
/// `MojoGetMessageData` return raw buffer pointers, so they are not in this
/// trait.
pub trait MessagePipeFunctions {
    /// `MojoCreateMessagePipe`: returns the two ends.
    fn mojo_create_message_pipe(
        &self,
        options: Option<&MojoCreateMessagePipeOptions>,
    ) -> Result<(MojoHandle, MojoHandle), MojoResult>;

    /// `MojoWriteMessage`.
    fn mojo_write_message(
        &self,
        message_pipe_handle: MojoHandle,
        message: MojoMessageHandle,
        options: Option<&MojoWriteMessageOptions>,
    ) -> Result<(), MojoResult>;

    /// `MojoReadMessage`.
    fn mojo_read_message(
        &self,
        message_pipe_handle: MojoHandle,
        options: Option<&MojoReadMessageOptions>,
    ) -> Result<MojoMessageHandle, MojoResult>;

    /// `MojoFuseMessagePipes`.
    fn mojo_fuse_message_pipes(
        &self,
        handle0: MojoHandle,
        handle1: MojoHandle,
        options: Option<&MojoFuseMessagePipesOptions>,
    ) -> Result<(), MojoResult>;

    /// `MojoCreateMessage`.
    fn mojo_create_message(
        &self,
        options: Option<&MojoCreateMessageOptions>,
    ) -> Result<MojoMessageHandle, MojoResult>;

    /// `MojoDestroyMessage`.
    fn mojo_destroy_message(&self, message: MojoMessageHandle) -> Result<(), MojoResult>;

    /// `MojoSerializeMessage`.
    fn mojo_serialize_message(
        &self,
        message: MojoMessageHandle,
        options: Option<&MojoSerializeMessageOptions>,
    ) -> Result<(), MojoResult>;

    /// `MojoReserveMessageCapacity`: returns the buffer size.
    fn mojo_reserve_message_capacity(
        &self,
        message: MojoMessageHandle,
        payload_buffer_size: u32,
    ) -> Result<u32, MojoResult>;

    /// `MojoSetMessageContext`. A null serializer or destructor is `None`.
    fn mojo_set_message_context(
        &self,
        message: MojoMessageHandle,
        context: usize,
        serializer: Option<MojoMessageContextSerializer>,
        destructor: Option<MojoMessageContextDestructor>,
        options: Option<&MojoSetMessageContextOptions>,
    ) -> Result<(), MojoResult>;

    /// `MojoGetMessageContext`.
    fn mojo_get_message_context(
        &self,
        message: MojoMessageHandle,
        options: Option<&MojoGetMessageContextOptions>,
    ) -> Result<usize, MojoResult>;

    /// `MojoNotifyBadMessage`. The error is bytes.
    fn mojo_notify_bad_message(
        &self,
        message: MojoMessageHandle,
        error: &[u8],
        options: Option<&MojoNotifyBadMessageOptions>,
    ) -> Result<(), MojoResult>;
}
