// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/public/c/system/data_pipe.h`.
//!
//! The header declares the data pipe functions of the Mojo system, and their
//! implementation is not in this slice. They are taken as the trait
//! [`MojoDataPipeSystem`], which the caller implements.

use crate::mojo_types::{MojoHandle, MojoResult};

/// `MojoCreateDataPipeFlags`.
pub type MojoCreateDataPipeFlags = u32;
pub const MOJO_LEGACY_CREATE_DATA_PIPE_FLAG_NONE: MojoCreateDataPipeFlags = 0;

/// `MojoCreateDataPipeOptions`.
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoCreateDataPipeOptions {
    pub struct_size: u32,
    pub flags: MojoCreateDataPipeFlags,
    pub element_num_bytes: u32,
    pub capacity_num_bytes: u32,
}

/// `MojoWriteDataFlags`.
pub type MojoWriteDataFlags = u32;
pub const MOJO_LEGACY_WRITE_DATA_FLAG_NONE: MojoWriteDataFlags = 0;
pub const MOJO_LEGACY_WRITE_DATA_FLAG_ALL_OR_NONE: MojoWriteDataFlags = 1 << 0;

/// `MojoWriteDataOptions`.
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoWriteDataOptions {
    pub struct_size: u32,
    pub flags: MojoWriteDataFlags,
}

/// `MojoBeginWriteDataFlags`.
pub type MojoBeginWriteDataFlags = u32;
pub const MOJO_LEGACY_BEGIN_WRITE_DATA_FLAG_NONE: MojoBeginWriteDataFlags = 0;
pub const MOJO_LEGACY_BEGIN_WRITE_DATA_FLAG_ALL_OR_NONE: MojoBeginWriteDataFlags = 1 << 0;

/// `MojoBeginWriteDataOptions`.
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoBeginWriteDataOptions {
    pub struct_size: u32,
    pub flags: MojoBeginWriteDataFlags,
}

/// `MojoEndWriteDataFlags`.
pub type MojoEndWriteDataFlags = u32;
pub const MOJO_LEGACY_END_WRITE_DATA_FLAG_NONE: MojoEndWriteDataFlags = 0;

/// `MojoEndWriteDataOptions`.
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoEndWriteDataOptions {
    pub struct_size: u32,
    pub flags: MojoEndWriteDataFlags,
}

/// `MojoReadDataFlags`.
pub type MojoReadDataFlags = u32;
pub const MOJO_LEGACY_READ_DATA_FLAG_NONE: MojoReadDataFlags = 0;
pub const MOJO_LEGACY_READ_DATA_FLAG_ALL_OR_NONE: MojoReadDataFlags = 1 << 0;
pub const MOJO_LEGACY_READ_DATA_FLAG_DISCARD: MojoReadDataFlags = 1 << 1;
pub const MOJO_LEGACY_READ_DATA_FLAG_QUERY: MojoReadDataFlags = 1 << 2;
pub const MOJO_LEGACY_READ_DATA_FLAG_PEEK: MojoReadDataFlags = 1 << 3;

/// `MojoReadDataOptions`.
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoReadDataOptions {
    pub struct_size: u32,
    pub flags: MojoReadDataFlags,
}

/// `MojoBeginReadDataFlags`.
pub type MojoBeginReadDataFlags = u32;
pub const MOJO_LEGACY_BEGIN_READ_DATA_FLAG_NONE: MojoBeginReadDataFlags = 0;

/// `MojoBeginReadDataOptions`.
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoBeginReadDataOptions {
    pub struct_size: u32,
    pub flags: MojoBeginReadDataFlags,
}

/// `MojoEndReadDataFlags`.
pub type MojoEndReadDataFlags = u32;
pub const MOJO_LEGACY_END_READ_DATA_FLAG_NONE: MojoEndReadDataFlags = 0;

/// `MojoEndReadDataOptions`.
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoEndReadDataOptions {
    pub struct_size: u32,
    pub flags: MojoEndReadDataFlags,
}

/// The data pipe functions of the Mojo system. The implementation is supplied by
/// the caller.
///
/// The C functions take pointers to out-values. Here the out-values are returned
/// with the result. A "begin" call keeps the buffer on the implementation's side,
/// and the matching "end" call hands back the number of bytes used.
pub trait MojoDataPipeSystem {
    /// `MojoCreateDataPipe`. Returns the result, the producer handle and the
    /// consumer handle.
    fn create_data_pipe(
        &self,
        options: Option<&MojoCreateDataPipeOptions>,
    ) -> (MojoResult, MojoHandle, MojoHandle);

    /// `MojoWriteData`. Writes `elements`. Returns the result and the number of
    /// bytes that were written.
    fn write_data(
        &self,
        data_pipe_producer_handle: MojoHandle,
        elements: &[u8],
        options: Option<&MojoWriteDataOptions>,
    ) -> (MojoResult, u32);

    /// `MojoBeginWriteData`. Returns the result and the size of the buffer that
    /// is now available for writing.
    fn begin_write_data(
        &self,
        data_pipe_producer_handle: MojoHandle,
        options: Option<&MojoBeginWriteDataOptions>,
    ) -> (MojoResult, u32);

    /// `MojoEndWriteData`. Ends a write that started with `begin_write_data`.
    fn end_write_data(
        &self,
        data_pipe_producer_handle: MojoHandle,
        num_bytes_written: u32,
        options: Option<&MojoEndWriteDataOptions>,
    ) -> MojoResult;

    /// `MojoReadData`. Reads into `elements`. Returns the result and the number
    /// of bytes that were read.
    fn read_data(
        &self,
        data_pipe_consumer_handle: MojoHandle,
        options: Option<&MojoReadDataOptions>,
        elements: &mut [u8],
    ) -> (MojoResult, u32);

    /// `MojoBeginReadData`. Returns the result and the size of the buffer that is
    /// now available for reading.
    fn begin_read_data(
        &self,
        data_pipe_consumer_handle: MojoHandle,
        options: Option<&MojoBeginReadDataOptions>,
    ) -> (MojoResult, u32);

    /// `MojoEndReadData`. Ends a read that started with `begin_read_data`.
    fn end_read_data(
        &self,
        data_pipe_consumer_handle: MojoHandle,
        num_bytes_read: u32,
        options: Option<&MojoEndReadDataOptions>,
    ) -> MojoResult;
}
