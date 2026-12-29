// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of files in `media/base` (slice `media-base-s7`).
//!
//! ## C++ files covered
//!
//! - `media/base/video_frame.h`
//! - `media/base/video_frame.cc`
//!
//! ## Not ported
//!
//! - Shared memory backing: `BackWithSharedMemory`, `BackWithOwnedSharedMemory`,
//!   `shm_region` and `IsValidSharedMemoryFrame`. `base::ReadOnlySharedMemoryRegion`
//!   is not in `chromium-base`.
//! - `WrapVideoFrame` with `STORAGE_SHMEM` frames. Such a frame is not wrapped:
//!   the function returns `None`.
//! - `GetVisibleSkYUVAPixmaps`, `GetWritableVisibleSkYUVAPixmaps`,
//!   `GetVisibleRGBPlanePixmap`, `GetWritableVisibleRGBPlanePixmap` and
//!   `GetVisiblePlaneSkPixmap`: they need Skia pixmaps.
//! - `WrapUnacceleratedIOSurface`: Apple only, not compiled on Linux.
//! - `AsHumanReadableString` prints the configuration and the timestamp only.
//!   The color space, the HDR metadata and the shared image are not printed:
//!   the HDR metadata has no `ToString` in the crates, and the color space
//!   needs a Skia trait for its text.
//! - `WrapExternal*` copy the caller's bytes into the frame, so the frame does
//!   not see later writes by the caller. This is listed as missing in
//!   `PORTED.tsv`.
//! - `writable_span` and the other writable accessors panic for a frame that
//!   wraps another frame, because the wrapped pixels sit behind an `Rc`.
//! - The `kVideoFrameRetainSharedImageOwnership` branch that makes an unowned
//!   copy of the shared image (`MakeUnowned`) is not ported: it needs a mappable
//!   buffer factory, which the functions do not take. The frame keeps the
//!   shared image, which is the branch the feature selects by default.
//! - `kVideoFrameAuxiliaryPixmapPlanes` is treated as enabled, which the C++
//!   code does by default on Linux. There is no switch for it.
//!
//! ## Tests not ported
//!
//! The tests of `media/base/video_frame_unittest.cc` that are ported are
//! `CreateZeroInitializedFrame`, `CreateBlackFrame`,
//! `DestructChainOfWrappedVideoFrames`, `WrapVideoFrame` (in part),
//! `WrapExternalData`, `IsValidConfig_OddCodedSize`, `CreateFrame_OddWidth`,
//! `CreateFrame_OddSize`, `RowsColumnsAndRowBytes`, `AllocationSize_OddSize`,
//! `NoFrameSizeExceedsUint32`, `WrapExternalDataWithInvalidLayout`,
//! `AccessPlaneDataSpans`, `WrappedPlaneDataAccess`, `WrapTrackingToken`,
//! `WrapMappableSharedImage`, `WrapExternalDmabufs`,
//! `WrapSharedImageUnsetReleaseSyncToken` and `WrapSharedImageSetReleaseSyncToken`.
//! `CreateFrame` is ported in part.
//!
//! - `CreateFrame`: the YV12 colour checks (`InitializeYV12Frame` and
//!   `ExpectFrameColor`) and the hash checks are not ported. The hash functions
//!   are ported: they take the SHA-256 implementation as a `Sha256Hasher`
//!   trait, which the test that uses them has not supplied.
//! - `WrapVideoFrame`: the check that clearing the metadata of the base frame
//!   does not change the wrapping frame. That needs `&mut` access to a frame
//!   that is shared, which this port does not give.
//! - `AccessPlaneDataSpans` compares the content of the planes, not their
//!   addresses, because `WrapExternalData` copies its input.
//! - `WrapExternalDmabufs` passes open descriptors on `/dev/null` where the C++
//!   test passes invalid ones, because an `OwnedFd` cannot be invalid.
//! - `WrapSharedMemory`, and `WrapMappableSharedImageWithAuxiliaryPlanes` and
//!   `WrapMappableSharedImageRejectsExtraPlanesWithoutTiledModifier`: the
//!   first needs shared memory. The other two need `clone_gpu_memory_buffer_handle`
//!   to return the planes of a native pixmap, and the fake mappable buffer of
//!   `gpu-command-buffer-client-s1::test_support` returns none. Their behaviour is
//!   ported; the tests are not.
//! - `CheckFrameExtents` needs the pixel hash. `SharedImageSkPixmaps` and
//!   `GetVisibleSkYUVAPixmaps` need Skia.
//! - `VideoFrameMetadata.MergeMetadata`, `VideoFrameMetadata.ClearTextureMetadata`
//!   and `VideoFrameMetadata.PartialMergeMetadata` test the class of
//!   `media-base-s3`, not this crate.
//!
//! ## Differences from the C++
//!
//! - `WrapExternal*` copies the caller's bytes into the frame. A frame that is
//!   shared between threads cannot hold a borrowed slice.
//! - Frames are shared with `Rc`, because `ClientSharedImage` in this workspace
//!   is not `Send`.
//! - Writes through a frame that wraps another frame (`WrapVideoFrame`) are not
//!   supported and panic. Reads go through the wrapped frame.
//! - The mutable accessors take `&mut self`. A frame that is shared with `Rc`
//!   must be unique to be written, so clients use `Rc::get_mut`.
//! - Buffers are aligned to the layout's `buffer_addr_align` by offsetting into
//!   a larger `Vec<u8>`, as the C++ code offsets into an allocation. The buffer
//!   is always zeroed, and a failed allocation returns `false` as in the C++ code.
//! - `WrapSharedImage` does not compare the format of the shared image with the
//!   pixel format: the C++ check that would report a mismatch is commented out.
//! - The hash functions take the SHA-256 implementation as a `Sha256Hasher`
//!   trait, because the crates do not have SHA-256.
//! - The layout factories of `video_frame_layout.cc` are private functions in
//!   `video_frame.rs`, because that file is not in this crate's slice.
//! - `SharedImageFormatToVideoPixelFormat` and `VideoPixelFormatToSharedImageFormat`
//!   of `format_utils.cc` are copied into `video_frame.rs` as public functions,
//!   because that file is not in this crate's slice.
//! - The `ID` type is `VideoFrameId`. `unique_id` comes from a process-wide
//!   atomic counter that starts at 1.

pub mod video_frame;

#[cfg(test)]
mod video_frame_tests;
