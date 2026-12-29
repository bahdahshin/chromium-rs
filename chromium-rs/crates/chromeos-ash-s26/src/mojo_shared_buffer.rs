// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/public/cpp/system/buffer.{h,cc}`.
//!
//! `SharedBufferHandle` is a strongly typed Mojo handle of a shared buffer. The
//! C++ calls the C functions `MojoCreateSharedBuffer`, `MojoDuplicateBufferHandle`,
//! `MojoGetBufferInfo` and `MojoMapBuffer` as globals. Here they are the trait
//! [`SharedBufferFunctions`], which the caller passes to each function. The
//! C functions `BufferFunctions` of `chromeos-ash-s3` cover the first three.
//!
//! The mapping of the C++ is a `unique_ptr` to the mapped memory, with a deleter
//! that calls `MojoUnmapBuffer`. Here the mapping is a `Box<dyn MappedBuffer>`,
//! whose `Drop` is the deleter. The mapped memory is read and written through
//! slices, so no raw pointer is held.
//!
//! The C++ `DCHECK` on the result of `MojoUnmapBuffer` is not ported.

use chromeos_ash_s1::mojo_types::{MojoHandle, MojoResult};
use chromeos_ash_s3::mojo_core::public::c::system::buffer::{
    BufferFunctions, MojoCreateSharedBufferOptions, MojoDuplicateBufferHandleOptions,
    MojoMapBufferOptions, MOJO_LEGACY_CREATE_SHARED_BUFFER_FLAG_NONE,
    MOJO_LEGACY_DUPLICATE_BUFFER_HANDLE_FLAG_NONE,
    MOJO_LEGACY_DUPLICATE_BUFFER_HANDLE_FLAG_READ_ONLY,
};
use chromeos_ash_s7::handle::{Handle, HandleLike, ScopedHandleBase};

/// The C functions of shared buffers that are not in [`BufferFunctions`]: the
/// mapping. `MojoMapBuffer` writes a pointer, which here is the
/// [`MappedBuffer`] that owns it.
pub trait SharedBufferFunctions: BufferFunctions {
    /// `MojoMapBuffer(buffer_handle, offset, num_bytes, options, &buffer)`. On
    /// failure the mapping is not made, and the error is returned.
    fn mojo_map_buffer(
        &self,
        buffer_handle: MojoHandle,
        offset: u64,
        num_bytes: u64,
        options: Option<&MojoMapBufferOptions>,
    ) -> Result<Box<dyn MappedBuffer>, MojoResult>;
}

/// The memory that `MojoMapBuffer` mapped. Dropping it calls `MojoUnmapBuffer`.
pub trait MappedBuffer {
    /// The mapped bytes.
    fn bytes(&self) -> &[u8];

    /// The mapped bytes, for writing.
    fn bytes_mut(&mut self) -> &mut [u8];
}

/// `mojo_legacy::ScopedSharedBufferMapping`: a mapping, or `None` for the
/// null mapping of a failed `Map`.
pub type ScopedSharedBufferMapping = Option<Box<dyn MappedBuffer>>;

/// `SharedBufferHandle::AccessMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessMode {
    /// `READ_WRITE`.
    ReadWrite,
    /// `READ_ONLY`.
    ReadOnly,
}

/// `mojo_legacy::SharedBufferHandle`: a `Handle` to a shared buffer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SharedBufferHandle(Handle);

impl HandleLike for SharedBufferHandle {
    fn from_value(value: MojoHandle) -> Self {
        SharedBufferHandle(Handle::new(value))
    }

    fn value(&self) -> MojoHandle {
        self.0.value()
    }
}

/// `ScopedSharedBufferHandle`: owns a `SharedBufferHandle` and closes it when
/// it is dropped.
pub type ScopedSharedBufferHandle = ScopedHandleBase<SharedBufferHandle>;

impl SharedBufferHandle {
    /// `SharedBufferHandle::Create(num_bytes)`. Returns an invalid handle on
    /// failure.
    pub fn create(system: &dyn SharedBufferFunctions, num_bytes: u64) -> ScopedSharedBufferHandle {
        let options = MojoCreateSharedBufferOptions {
            struct_size: std::mem::size_of::<MojoCreateSharedBufferOptions>() as u32,
            flags: MOJO_LEGACY_CREATE_SHARED_BUFFER_FLAG_NONE,
        };
        let handle = match system.mojo_create_shared_buffer(num_bytes, Some(&options)) {
            Ok(value) => SharedBufferHandle::from_value(value),
            Err(_) => SharedBufferHandle::default(),
        };
        ScopedHandleBase::new(handle)
    }

    /// `Clone(access_mode)`: a new handle to the same buffer. If `access_mode`
    /// is [`AccessMode::ReadOnly`], the new handle is read-only. Returns an
    /// empty result when this handle is invalid, or the duplication fails.
    pub fn clone_with_access(
        &self,
        system: &dyn SharedBufferFunctions,
        access_mode: AccessMode,
    ) -> ScopedSharedBufferHandle {
        if !self.is_valid() {
            return ScopedHandleBase::new(SharedBufferHandle::default());
        }
        let mut flags = MOJO_LEGACY_DUPLICATE_BUFFER_HANDLE_FLAG_NONE;
        if access_mode == AccessMode::ReadOnly {
            flags |= MOJO_LEGACY_DUPLICATE_BUFFER_HANDLE_FLAG_READ_ONLY;
        }
        let options = MojoDuplicateBufferHandleOptions {
            struct_size: std::mem::size_of::<MojoDuplicateBufferHandleOptions>() as u32,
            flags,
        };
        let result = match system.mojo_duplicate_buffer_handle(self.value(), Some(&options)) {
            Ok(value) => SharedBufferHandle::from_value(value),
            Err(_) => SharedBufferHandle::default(),
        };
        ScopedHandleBase::new(result)
    }

    /// `Map(size)`: maps `size` bytes from the start. See [`Self::map_at_offset`].
    pub fn map(&self, system: &dyn SharedBufferFunctions, size: u64) -> ScopedSharedBufferMapping {
        self.map_at_offset(system, size, 0)
    }

    /// `MapAtOffset(size, offset)`: maps `size` bytes that start `offset` bytes
    /// into the buffer. Returns `None` (the null mapping) on failure.
    pub fn map_at_offset(
        &self,
        system: &dyn SharedBufferFunctions,
        size: u64,
        offset: u64,
    ) -> ScopedSharedBufferMapping {
        // The C++ passes no options to MojoMapBuffer.
        system
            .mojo_map_buffer(self.value(), offset, size, None)
            .ok()
    }

    /// `GetSize()`: the size of the buffer in bytes, or 0 if the call fails.
    pub fn get_size(&self, system: &dyn SharedBufferFunctions) -> u64 {
        // The C++ passes no options to MojoGetBufferInfo.
        match system.mojo_get_buffer_info(self.value(), None) {
            Ok(info) => info.size,
            Err(_) => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromeos_ash_s3::mojo_core::public::c::system::buffer::{
        MojoGetBufferInfoOptions, MojoSharedBufferInfo,
    };

    /// A fake core: a buffer of `size` bytes that is valid while it is alive.
    struct FakeCore {
        size: u64,
    }

    impl BufferFunctions for FakeCore {
        fn mojo_create_shared_buffer(
            &self,
            _num_bytes: u64,
            _options: Option<&MojoCreateSharedBufferOptions>,
        ) -> Result<MojoHandle, MojoResult> {
            Err(1)
        }

        fn mojo_duplicate_buffer_handle(
            &self,
            _buffer_handle: MojoHandle,
            _options: Option<&MojoDuplicateBufferHandleOptions>,
        ) -> Result<MojoHandle, MojoResult> {
            Err(1)
        }

        fn mojo_get_buffer_info(
            &self,
            _buffer_handle: MojoHandle,
            _options: Option<&MojoGetBufferInfoOptions>,
        ) -> Result<MojoSharedBufferInfo, MojoResult> {
            Ok(MojoSharedBufferInfo {
                struct_size: 0,
                size: self.size,
            })
        }
    }

    impl SharedBufferFunctions for FakeCore {
        fn mojo_map_buffer(
            &self,
            _buffer_handle: MojoHandle,
            _offset: u64,
            _num_bytes: u64,
            _options: Option<&MojoMapBufferOptions>,
        ) -> Result<Box<dyn MappedBuffer>, MojoResult> {
            Err(1)
        }
    }

    #[test]
    fn get_size_is_zero_when_the_call_fails() {
        let core = FakeCore { size: 64 };
        assert_eq!(64, SharedBufferHandle::default().get_size(&core));
    }

    #[test]
    fn invalid_handle_clones_to_an_empty_handle() {
        let core = FakeCore { size: 0 };
        let clone = SharedBufferHandle::default().clone_with_access(&core, AccessMode::ReadOnly);
        assert!(!clone.is_valid());
    }
}
