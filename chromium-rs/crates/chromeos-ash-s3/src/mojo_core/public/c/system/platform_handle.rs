// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/public/c/system/platform_handle.h`.
//!
//! The constants and structs are ported, and so are the four `Mojo*` functions
//! as the trait [`PlatformHandleFunctions`], which the core implements.

use chromeos_ash_s1::mojo_types::{MojoHandle, MojoResult};

/// `MojoPlatformHandleType`.
pub type MojoPlatformHandleType = u32;

/// `MOJO_LEGACY_PLATFORM_HANDLE_TYPE_INVALID`.
pub const MOJO_LEGACY_PLATFORM_HANDLE_TYPE_INVALID: MojoPlatformHandleType = 0;
/// `MOJO_LEGACY_PLATFORM_HANDLE_TYPE_FILE_DESCRIPTOR`.
pub const MOJO_LEGACY_PLATFORM_HANDLE_TYPE_FILE_DESCRIPTOR: MojoPlatformHandleType = 1;
/// `MOJO_LEGACY_PLATFORM_HANDLE_TYPE_MACH_PORT`.
pub const MOJO_LEGACY_PLATFORM_HANDLE_TYPE_MACH_PORT: MojoPlatformHandleType = 2;
/// `MOJO_LEGACY_PLATFORM_HANDLE_TYPE_WINDOWS_HANDLE`.
pub const MOJO_LEGACY_PLATFORM_HANDLE_TYPE_WINDOWS_HANDLE: MojoPlatformHandleType = 3;
/// `MOJO_LEGACY_PLATFORM_HANDLE_TYPE_FUCHSIA_HANDLE`.
pub const MOJO_LEGACY_PLATFORM_HANDLE_TYPE_FUCHSIA_HANDLE: MojoPlatformHandleType = 4;
/// `MOJO_LEGACY_PLATFORM_HANDLE_TYPE_MACH_SEND_RIGHT`, the same as the Mach port.
pub const MOJO_LEGACY_PLATFORM_HANDLE_TYPE_MACH_SEND_RIGHT: MojoPlatformHandleType =
    MOJO_LEGACY_PLATFORM_HANDLE_TYPE_MACH_PORT;
/// `MOJO_LEGACY_PLATFORM_HANDLE_TYPE_MACH_RECEIVE_RIGHT`.
pub const MOJO_LEGACY_PLATFORM_HANDLE_TYPE_MACH_RECEIVE_RIGHT: MojoPlatformHandleType = 5;
/// `MOJO_LEGACY_PLATFORM_HANDLE_TYPE_BINDER`.
pub const MOJO_LEGACY_PLATFORM_HANDLE_TYPE_BINDER: MojoPlatformHandleType = 6;

/// `struct MojoPlatformHandle`. The C field `type` is `handle_type`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoPlatformHandle {
    /// `struct_size`: the size of this struct, which must be 16.
    pub struct_size: u32,
    /// `type`.
    pub handle_type: MojoPlatformHandleType,
    /// `value`: the platform handle value.
    pub value: u64,
}

/// `MojoWrapPlatformHandleFlags`.
pub type MojoWrapPlatformHandleFlags = u32;
/// `MOJO_LEGACY_WRAP_PLATFORM_HANDLE_FLAG_NONE`.
pub const MOJO_LEGACY_WRAP_PLATFORM_HANDLE_FLAG_NONE: MojoWrapPlatformHandleFlags = 0;

/// `struct MojoWrapPlatformHandleOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoWrapPlatformHandleOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoWrapPlatformHandleFlags,
}

/// `MojoUnwrapPlatformHandleFlags`.
pub type MojoUnwrapPlatformHandleFlags = u32;
/// `MOJO_LEGACY_UNWRAP_PLATFORM_HANDLE_FLAG_NONE`.
pub const MOJO_LEGACY_UNWRAP_PLATFORM_HANDLE_FLAG_NONE: MojoUnwrapPlatformHandleFlags = 0;

/// `struct MojoUnwrapPlatformHandleOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoUnwrapPlatformHandleOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoUnwrapPlatformHandleFlags,
}

/// `struct MojoSharedBufferGuid`: the identity of a shared buffer.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoSharedBufferGuid {
    /// `high`.
    pub high: u64,
    /// `low`.
    pub low: u64,
}

/// `MojoPlatformSharedMemoryRegionAccessMode`.
pub type MojoPlatformSharedMemoryRegionAccessMode = u32;
/// `MOJO_LEGACY_PLATFORM_SHARED_MEMORY_REGION_ACCESS_MODE_READ_ONLY`.
pub const MOJO_LEGACY_PLATFORM_SHARED_MEMORY_REGION_ACCESS_MODE_READ_ONLY:
    MojoPlatformSharedMemoryRegionAccessMode = 0;
/// `MOJO_LEGACY_PLATFORM_SHARED_MEMORY_REGION_ACCESS_MODE_WRITABLE`.
pub const MOJO_LEGACY_PLATFORM_SHARED_MEMORY_REGION_ACCESS_MODE_WRITABLE:
    MojoPlatformSharedMemoryRegionAccessMode = 1;
/// `MOJO_LEGACY_PLATFORM_SHARED_MEMORY_REGION_ACCESS_MODE_UNSAFE`.
pub const MOJO_LEGACY_PLATFORM_SHARED_MEMORY_REGION_ACCESS_MODE_UNSAFE:
    MojoPlatformSharedMemoryRegionAccessMode = 2;

/// `MojoWrapPlatformSharedMemoryRegionFlags`.
pub type MojoWrapPlatformSharedMemoryRegionFlags = u32;
/// `MOJO_LEGACY_WRAP_PLATFORM_SHARED_BUFFER_HANDLE_FLAG_NONE`.
pub const MOJO_LEGACY_WRAP_PLATFORM_SHARED_BUFFER_HANDLE_FLAG_NONE:
    MojoWrapPlatformSharedMemoryRegionFlags = 0;

/// `struct MojoWrapPlatformSharedMemoryRegionOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoWrapPlatformSharedMemoryRegionOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoWrapPlatformSharedMemoryRegionFlags,
}

/// `MojoUnwrapPlatformSharedMemoryRegionFlags`.
pub type MojoUnwrapPlatformSharedMemoryRegionFlags = u32;
/// `MOJO_LEGACY_UNWRAP_PLATFORM_SHARED_BUFFER_HANDLE_FLAG_NONE`.
pub const MOJO_LEGACY_UNWRAP_PLATFORM_SHARED_BUFFER_HANDLE_FLAG_NONE:
    MojoUnwrapPlatformSharedMemoryRegionFlags = 0;

/// `struct MojoUnwrapPlatformSharedMemoryRegionOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoUnwrapPlatformSharedMemoryRegionOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoUnwrapPlatformSharedMemoryRegionFlags,
}

/// The `Mojo*` platform handle functions. The core implements them, and the
/// caller supplies the implementation. A null options pointer is `None`.
pub trait PlatformHandleFunctions {
    /// `MojoWrapPlatformHandle`.
    fn mojo_wrap_platform_handle(
        &self,
        platform_handle: &MojoPlatformHandle,
        options: Option<&MojoWrapPlatformHandleOptions>,
    ) -> Result<MojoHandle, MojoResult>;

    /// `MojoUnwrapPlatformHandle`.
    fn mojo_unwrap_platform_handle(
        &self,
        mojo_handle: MojoHandle,
        options: Option<&MojoUnwrapPlatformHandleOptions>,
    ) -> Result<MojoPlatformHandle, MojoResult>;

    /// `MojoWrapPlatformSharedMemoryRegion`.
    fn mojo_wrap_platform_shared_memory_region(
        &self,
        platform_handles: &[MojoPlatformHandle],
        num_bytes: u64,
        guid: &MojoSharedBufferGuid,
        access_mode: MojoPlatformSharedMemoryRegionAccessMode,
        options: Option<&MojoWrapPlatformSharedMemoryRegionOptions>,
    ) -> Result<MojoHandle, MojoResult>;

    /// `MojoUnwrapPlatformSharedMemoryRegion`.
    fn mojo_unwrap_platform_shared_memory_region(
        &self,
        mojo_handle: MojoHandle,
        options: Option<&MojoUnwrapPlatformSharedMemoryRegionOptions>,
    ) -> Result<UnwrappedSharedMemoryRegion, MojoResult>;
}

/// What `MojoUnwrapPlatformSharedMemoryRegion` gives back.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UnwrappedSharedMemoryRegion {
    /// `platform_handles`, with `num_platform_handles` entries.
    pub platform_handles: Vec<MojoPlatformHandle>,
    /// `num_bytes`.
    pub num_bytes: u64,
    /// `guid`.
    pub guid: MojoSharedBufferGuid,
    /// `access_mode`.
    pub access_mode: MojoPlatformSharedMemoryRegionAccessMode,
}
