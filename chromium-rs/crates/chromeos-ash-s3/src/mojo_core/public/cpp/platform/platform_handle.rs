// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/public/cpp/platform/platform_handle.h`
//! and `.cc`, for Linux and ChromeOS.
//!
//! The Windows, Fuchsia and Apple branches are not ported. Here a handle is
//! either empty or a file descriptor, as on POSIX.
//!
//! The C++ `PlatformHandle(ScopedFD)` constructor always gives a `kFd` handle,
//! even if the descriptor is invalid. Here an invalid descriptor cannot be
//! held, so such a handle is empty. See the crate documentation.

use std::os::fd::{IntoRawFd, OwnedFd, RawFd};

use crate::mojo_core::public::c::system::platform_handle::{
    MojoPlatformHandle, MOJO_LEGACY_PLATFORM_HANDLE_TYPE_FILE_DESCRIPTOR,
    MOJO_LEGACY_PLATFORM_HANDLE_TYPE_INVALID,
};

/// The size of `MojoPlatformHandle`, which is the smallest `struct_size` that
/// is accepted.
const MOJO_PLATFORM_HANDLE_SIZE: u32 = 16;

/// `PlatformHandle::Type`, the kinds that exist on Linux.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlatformHandleType {
    /// `kNone`: the handle is empty.
    #[default]
    None,
    /// `kFd`: the handle is a file descriptor.
    Fd,
}

/// `mojo_legacy::PlatformHandle`: a platform handle that owns its resource.
#[derive(Debug, Default)]
pub struct PlatformHandle {
    handle_type: PlatformHandleType,
    fd: Option<OwnedFd>,
}

impl PlatformHandle {
    /// `PlatformHandle(ScopedFD fd)`: a file descriptor handle.
    pub fn from_fd(fd: OwnedFd) -> Self {
        Self {
            handle_type: PlatformHandleType::Fd,
            fd: Some(fd),
        }
    }

    /// `type()`.
    pub fn handle_type(&self) -> PlatformHandleType {
        self.handle_type
    }

    /// `reset()`: the handle is empty, and the resource is closed.
    pub fn reset(&mut self) {
        self.handle_type = PlatformHandleType::None;
        self.fd = None;
    }

    /// `release()`: the handle is empty, and the resource is not closed.
    pub fn release(&mut self) {
        self.handle_type = PlatformHandleType::None;
        if let Some(fd) = self.fd.take() {
            // The descriptor stays open and is leaked, as in C++.
            let _ = fd.into_raw_fd();
        }
    }

    /// `Clone()`: a handle to a duplicate of the descriptor. If the
    /// duplication fails, the result is empty.
    pub fn clone_handle(&self) -> Self {
        match self.fd.as_ref().map(OwnedFd::try_clone) {
            Some(Ok(fd)) => Self::from_fd(fd),
            _ => Self::default(),
        }
    }

    /// `ToMojoPlatformHandle(handle, out_handle)`: gives the descriptor to the
    /// returned struct, which then owns it. An empty handle gives the invalid
    /// type with value zero.
    pub fn to_mojo_platform_handle(self) -> MojoPlatformHandle {
        match self.fd {
            Some(fd) if self.handle_type == PlatformHandleType::Fd => MojoPlatformHandle {
                struct_size: MOJO_PLATFORM_HANDLE_SIZE,
                handle_type: MOJO_LEGACY_PLATFORM_HANDLE_TYPE_FILE_DESCRIPTOR,
                value: fd.into_raw_fd() as u64,
            },
            _ => MojoPlatformHandle {
                struct_size: MOJO_PLATFORM_HANDLE_SIZE,
                handle_type: MOJO_LEGACY_PLATFORM_HANDLE_TYPE_INVALID,
                value: 0,
            },
        }
    }

    /// `FromMojoPlatformHandle(handle)`.
    ///
    /// The C++ takes ownership of the descriptor value. Taking ownership of a
    /// raw descriptor is `unsafe`, so the caller passes `adopt_fd`, which turns
    /// the value into an `OwnedFd`. The caller must pass a descriptor that is
    /// open and not owned by anything else.
    ///
    /// A struct that is too small, an invalid type, or a value that is not a
    /// file descriptor gives an empty handle. So does a negative value, which
    /// cannot be an `OwnedFd`.
    pub fn from_mojo_platform_handle(
        handle: &MojoPlatformHandle,
        adopt_fd: impl FnOnce(RawFd) -> OwnedFd,
    ) -> Self {
        if handle.struct_size < MOJO_PLATFORM_HANDLE_SIZE
            || handle.handle_type == MOJO_LEGACY_PLATFORM_HANDLE_TYPE_INVALID
            || handle.handle_type != MOJO_LEGACY_PLATFORM_HANDLE_TYPE_FILE_DESCRIPTOR
        {
            return Self::default();
        }
        // `static_cast<int>` of the value: the low 32 bits.
        let raw = handle.value as i32;
        if raw < 0 {
            return Self::default();
        }
        Self::from_fd(adopt_fd(raw))
    }

    /// `is_valid()`: the same as [`PlatformHandle::is_valid_fd`] on POSIX.
    pub fn is_valid(&self) -> bool {
        self.is_valid_fd()
    }

    /// `is_valid_fd()`.
    pub fn is_valid_fd(&self) -> bool {
        self.fd.is_some()
    }

    /// `is_fd()`.
    pub fn is_fd(&self) -> bool {
        self.handle_type == PlatformHandleType::Fd
    }

    /// `GetFD()`: the descriptor, which is still owned by the handle.
    pub fn get_fd(&self) -> Option<&OwnedFd> {
        self.fd.as_ref()
    }

    /// `TakeFD()`: the descriptor, which the caller now owns. The handle is
    /// empty if it was a file descriptor.
    pub fn take_fd(&mut self) -> Option<OwnedFd> {
        if self.handle_type == PlatformHandleType::Fd {
            self.handle_type = PlatformHandleType::None;
        }
        self.fd.take()
    }

    /// `ReleaseFD()`: the raw descriptor, which the caller now owns and must
    /// close. `None` if there was no descriptor.
    pub fn release_fd(&mut self) -> Option<RawFd> {
        if self.handle_type == PlatformHandleType::Fd {
            self.handle_type = PlatformHandleType::None;
        }
        self.fd.take().map(IntoRawFd::into_raw_fd)
    }

    /// `is_valid_platform_file()`.
    pub fn is_valid_platform_file(&self) -> bool {
        self.is_valid_fd()
    }

    /// `TakePlatformFile()`.
    pub fn take_platform_file(&mut self) -> Option<OwnedFd> {
        self.take_fd()
    }

    /// `ReleasePlatformFile()`.
    pub fn release_platform_file(&mut self) -> Option<RawFd> {
        self.release_fd()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_handle_is_invalid() {
        let mut handle = PlatformHandle::default();
        assert_eq!(handle.handle_type(), PlatformHandleType::None);
        assert!(!handle.is_valid());
        assert!(!handle.is_fd());
        assert!(handle.take_fd().is_none());
        assert!(handle.release_fd().is_none());
        assert_eq!(
            handle.to_mojo_platform_handle(),
            MojoPlatformHandle {
                struct_size: 16,
                handle_type: MOJO_LEGACY_PLATFORM_HANDLE_TYPE_INVALID,
                value: 0,
            }
        );
    }

    #[test]
    fn from_mojo_rejects_bad_structs() {
        let adopt = |_: RawFd| -> OwnedFd { unreachable!("not called") };
        let small = MojoPlatformHandle {
            struct_size: 15,
            handle_type: MOJO_LEGACY_PLATFORM_HANDLE_TYPE_FILE_DESCRIPTOR,
            value: 3,
        };
        assert_eq!(
            PlatformHandle::from_mojo_platform_handle(&small, adopt).handle_type(),
            PlatformHandleType::None
        );
        let other_type = MojoPlatformHandle {
            struct_size: 16,
            handle_type: MOJO_LEGACY_PLATFORM_HANDLE_TYPE_INVALID,
            value: 3,
        };
        assert!(!PlatformHandle::from_mojo_platform_handle(&other_type, adopt).is_fd());
    }
}
