// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/public/c/system/buffer.h`.
//!
//! The flags and structs are ported. The three functions that take and return
//! plain values are the trait [`BufferFunctions`]. `MojoMapBuffer` and
//! `MojoUnmapBuffer` are not ported, see the crate documentation.

use chromeos_ash_s1::mojo_types::{MojoHandle, MojoResult};

/// `MojoCreateSharedBufferFlags`.
pub type MojoCreateSharedBufferFlags = u32;
/// `MOJO_LEGACY_CREATE_SHARED_BUFFER_FLAG_NONE`.
pub const MOJO_LEGACY_CREATE_SHARED_BUFFER_FLAG_NONE: MojoCreateSharedBufferFlags = 0;

/// `struct MojoCreateSharedBufferOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoCreateSharedBufferOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoCreateSharedBufferFlags,
}

/// `MojoGetBufferInfoFlags`.
pub type MojoGetBufferInfoFlags = u32;
/// `MOJO_LEGACY_GET_BUFFER_INFO_FLAG_NONE`.
pub const MOJO_LEGACY_GET_BUFFER_INFO_FLAG_NONE: MojoGetBufferInfoFlags = 0;

/// `struct MojoGetBufferInfoOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoGetBufferInfoOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoGetBufferInfoFlags,
}

/// `struct MojoSharedBufferInfo`: the size of a buffer.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoSharedBufferInfo {
    /// `struct_size`.
    pub struct_size: u32,
    /// `size`: the size of the buffer in bytes.
    pub size: u64,
}

/// `MojoDuplicateBufferHandleFlags`.
pub type MojoDuplicateBufferHandleFlags = u32;
/// `MOJO_LEGACY_DUPLICATE_BUFFER_HANDLE_FLAG_NONE`.
pub const MOJO_LEGACY_DUPLICATE_BUFFER_HANDLE_FLAG_NONE: MojoDuplicateBufferHandleFlags = 0;
/// `MOJO_LEGACY_DUPLICATE_BUFFER_HANDLE_FLAG_READ_ONLY`.
pub const MOJO_LEGACY_DUPLICATE_BUFFER_HANDLE_FLAG_READ_ONLY: MojoDuplicateBufferHandleFlags =
    1 << 0;

/// `struct MojoDuplicateBufferHandleOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoDuplicateBufferHandleOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoDuplicateBufferHandleFlags,
}

/// `MojoMapBufferFlags`.
pub type MojoMapBufferFlags = u32;
/// `MOJO_LEGACY_MAP_BUFFER_FLAG_NONE`.
pub const MOJO_LEGACY_MAP_BUFFER_FLAG_NONE: MojoMapBufferFlags = 0;

/// `struct MojoMapBufferOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoMapBufferOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoMapBufferFlags,
}

/// The `Mojo*` buffer functions that take and return plain values. The core
/// implements them. `MojoMapBuffer` and `MojoUnmapBuffer` return raw pointers,
/// so they are not in this trait.
pub trait BufferFunctions {
    /// `MojoCreateSharedBuffer`.
    fn mojo_create_shared_buffer(
        &self,
        num_bytes: u64,
        options: Option<&MojoCreateSharedBufferOptions>,
    ) -> Result<MojoHandle, MojoResult>;

    /// `MojoDuplicateBufferHandle`.
    fn mojo_duplicate_buffer_handle(
        &self,
        buffer_handle: MojoHandle,
        options: Option<&MojoDuplicateBufferHandleOptions>,
    ) -> Result<MojoHandle, MojoResult>;

    /// `MojoGetBufferInfo`.
    fn mojo_get_buffer_info(
        &self,
        buffer_handle: MojoHandle,
        options: Option<&MojoGetBufferInfoOptions>,
    ) -> Result<MojoSharedBufferInfo, MojoResult>;
}
