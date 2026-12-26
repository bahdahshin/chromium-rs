// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/core/platform_handle_utils.h`
//! and `.cc`, for Linux and ChromeOS.
//!
//! The Windows, Fuchsia, Apple and Android branches are not ported. On Linux,
//! a shared memory handle is a pair of descriptors.

use std::os::fd::OwnedFd;

use crate::mojo_core::public::c::system::invitation::MojoPlatformProcessHandle;
use crate::mojo_core::public::cpp::platform::platform_handle::{
    PlatformHandle, PlatformHandleType,
};
use chromeos_ash_s1::mojo_types::{MojoResult, MOJO_LEGACY_RESULT_INVALID_ARGUMENT};

/// `base::subtle::ScopedFDPair`: the descriptors of a shared memory handle.
/// The read-only descriptor may be absent.
#[derive(Debug, Default)]
pub struct ScopedFdPair {
    /// The descriptor of the memory.
    pub fd: Option<OwnedFd>,
    /// The descriptor of the read-only view, if there is one.
    pub readonly_fd: Option<OwnedFd>,
}

/// A `PlatformHandle` from an optional descriptor. The C++ `PlatformHandle(fd)`
/// always gives a `kFd` handle. Here a missing descriptor gives an empty handle.
fn platform_handle_from_optional_fd(fd: Option<OwnedFd>) -> PlatformHandle {
    match fd {
        Some(fd) => PlatformHandle::from_fd(fd),
        None => PlatformHandle::default(),
    }
}

/// `ExtractPlatformHandlesFromSharedMemoryRegionHandle(handle)`: converts a
/// shared memory handle into the platform handles of the memory and of its
/// read-only view. Returns `(extracted_handle, extracted_readonly_handle)`.
pub fn extract_platform_handles_from_shared_memory_region_handle(
    handle: ScopedFdPair,
) -> (PlatformHandle, PlatformHandle) {
    (
        platform_handle_from_optional_fd(handle.fd),
        platform_handle_from_optional_fd(handle.readonly_fd),
    )
}

/// `CreateSharedMemoryRegionHandleFromPlatformHandles(handle, readonly_handle)`:
/// takes the descriptors of both handles. The read-only handle may be empty.
pub fn create_shared_memory_region_handle_from_platform_handles(
    mut handle: PlatformHandle,
    mut readonly_handle: PlatformHandle,
) -> ScopedFdPair {
    ScopedFdPair {
        fd: handle.take_fd(),
        readonly_fd: readonly_handle.take_fd(),
    }
}

/// `UnwrapAndClonePlatformProcessHandle(process_handle, process)`.
///
/// Returns the process of the handle, where `None` is the null process
/// (`base::Process()`). The process id is not duplicated or checked, as on
/// Linux. A struct that is too small gives `MOJO_RESULT_INVALID_ARGUMENT`.
pub fn unwrap_and_clone_platform_process_handle(
    process_handle: &MojoPlatformProcessHandle,
) -> Result<Option<i32>, MojoResult> {
    const MOJO_PLATFORM_PROCESS_HANDLE_SIZE: u32 = 16;
    if process_handle.struct_size < MOJO_PLATFORM_PROCESS_HANDLE_SIZE {
        return Err(MOJO_LEGACY_RESULT_INVALID_ARGUMENT);
    }
    // `static_cast<base::ProcessHandle>(value)`, the low 32 bits.
    let in_handle = process_handle.value as i32;
    if in_handle == 0 {
        return Ok(None);
    }
    Ok(Some(in_handle))
}

/// Whether a handle is a file descriptor handle.
pub fn is_fd_handle(handle: &PlatformHandle) -> bool {
    handle.handle_type() == PlatformHandleType::Fd
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn process_handle_rules() {
        let small = MojoPlatformProcessHandle {
            struct_size: 8,
            value: 5,
        };
        assert_eq!(
            unwrap_and_clone_platform_process_handle(&small),
            Err(MOJO_LEGACY_RESULT_INVALID_ARGUMENT)
        );
        let null = MojoPlatformProcessHandle {
            struct_size: 16,
            value: 0,
        };
        assert_eq!(unwrap_and_clone_platform_process_handle(&null), Ok(None));
        let pid = MojoPlatformProcessHandle {
            struct_size: 16,
            value: 42,
        };
        assert_eq!(unwrap_and_clone_platform_process_handle(&pid), Ok(Some(42)));
    }

    #[test]
    fn empty_handles_give_empty_pair() {
        let pair = create_shared_memory_region_handle_from_platform_handles(
            PlatformHandle::default(),
            PlatformHandle::default(),
        );
        assert!(pair.fd.is_none() && pair.readonly_fd.is_none());
        let (a, b) =
            extract_platform_handles_from_shared_memory_region_handle(ScopedFdPair::default());
        assert!(!is_fd_handle(&a) && !is_fd_handle(&b));
    }
}
