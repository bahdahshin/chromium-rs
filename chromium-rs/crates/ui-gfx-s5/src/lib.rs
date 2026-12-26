// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the `ui/gfx` slice `ui-gfx-s5`, with the URL files it
//! includes.
//!
//! C++ files covered:
//!
//! - `ui/gfx/hdr_metadata.h` and `ui/gfx/hdr_metadata.cc`, in part, as
//!   [`hdr_metadata`]
//! - `ui/gfx/generic_shared_memory_id.h` and `.cc` as
//!   [`generic_shared_memory_id`], in part
//! - `ui/gfx/gpu_memory_buffer_handle.h` and `.cc`, for the Linux kinds, as
//!   [`gpu_memory_buffer_handle`], in part
//! - `ui/platform_window/platform_window_delegate.h` and `.cc` as
//!   [`platform_window_delegate`], in part
//! - `ui/platform_window/platform_window.h` and `.cc` as [`platform_window`],
//!   in part
//! - `ui/base/owned_window_anchor.h` as [`owned_window_anchor`]
//! - `url/url_canon_path.cc` as [`url_canon_path`]
//! - `url/url_canon_relative.cc` as [`url_canon_relative`]
//! - `url/url_parse_file.cc` as [`url_parse_file`]
//! - `url/url_idna_icu.cc` as [`url_idna_icu`], in part
//!
//! The files `url/url_canon_path.cc`, `url/url_canon_relative.cc` and
//! `url/url_parse_file.cc` are fully ported, except for their Windows branches.
//!
//! ## Not ported
//!
//! - `hdr_metadata.cc`: `ToString`, which needs the `toString` of the Skia
//!   types. Their text form is Skia code, and it is not in any crate.
//! - `url_idna_icu.cc`: `CreateIDNA` and `GetUIDNA`, the ICU UTS 46 handle.
//!   The caller's [`third_party_api::icu::Idna`] implementation holds it.
//! - Windows, Apple, Android and Fuchsia code, marked `other-system` in
//!   `PORTED.tsv`. The Fuchsia field `system_ui_overlap` of `BoundsChange`, and
//!   the Windows `DXGIHandle` class, are in the same group.
//!
//! ## Tests not ported
//!
//! - The slice has no C++ unit tests for these files. The tests in this crate
//!   are written from the C++ code, with the expected values derived from it.
//!   They cover the path canonicalizer, the file URL parser, the IDNA
//!   wrapper and its ICU error filter, the HDR metadata, the shared memory id,
//!   the shared memory handle and the owned window anchor.
//!
//! ## Differences from the C++
//!
//! - `platform_window.h` and `platform_window_delegate.h` use associated types
//!   for the types that are not ported: `PlatformWindow::PlatformCursor` for
//!   `ui::PlatformCursor`, `PlatformWindow::Transform` for `gfx::Transform`,
//!   `PlatformWindowDelegate::Event` for `ui::Event` and
//!   `PlatformWindowDelegate::Path` for `SkPath`. `gfx::Transform` is in
//!   `ui-gfx-s4`, which depends on this crate. `OwnedWindowAnchor` is ported in
//!   `owned_window_anchor.rs`, with its bit operators as functions.
//! - `SetShape` takes its rectangles as an `Option<Vec<Rect>>`, where C++ takes
//!   a `unique_ptr`.
//! - `GpuMemoryBufferHandle::from_shared_memory_region` returns `None` for an
//!   invalid region, where the C++ constructor CHECKs. `region()` and
//!   `into_region()` return `None` for another kind of buffer, where the C++
//!   accessors CHECK.
//! - `SetExtendedRangeWithHeadroom` returns false and changes nothing when the
//!   headroom is outside `0..=6`, where the C++ code CHECKs.
//! - `SetSerializedAgtm` takes the Skia parser as the trait `SkHdrAgtmParser`,
//!   with Skia's default HDR reference white, and the state of the
//!   `kHdrAgtmParseOldSyntax` feature as a parameter. `HDRMetadata(skhdr::Metadata)`
//!   takes the trait `SkHdrMetadata`.
//! - `GetGenericSharedGpuMemoryGUIDForTracing` takes the caller's [`Digest`]
//!   for the SHA-256, and returns the guid as a `u64`, or `None` when the digest
//!   is too short.
//! - `hash<std::pair<GenericSharedMemoryId, Second>>` is `hash_pair`, with the
//!   trait `HashIntsValue` for the second value.
//! - `url_idna_icu`: the feature list is not an argument, so the ContextJ rule
//!   uses the default of its feature.
//! - The URL parsers and canonicalizers that are not in this slice are traits.
//!   [`url_parse_file::ParseDeps`] has `ExtractScheme` and `ParsePathInternal`.
//!   [`url_canon_relative::RelativeDeps`] has them, the parsers of the
//!   relative URL, the length and the component count of a parsed URL, and the
//!   `url-s1` [`url_s1::canonicalizers::OtherCanonicalizers`]. The caller
//!   supplies the implementations. The logic of the functions is all here.
//! - The feature flags are read with their default values, as the C++ does
//!   when no feature list is given.
//! - `BackUpToPreviousSlash` does nothing for arguments that do not fit the
//!   output, where the C++ CHECKs and aborts.
//! - `scoped_refptr<DisplayColorSpacesRef>` is `Arc`, and `std::u16string` is
//!   `&[u16]`.

pub mod generic_shared_memory_id;
pub mod gpu_memory_buffer_handle;
pub mod hdr_metadata;
pub mod owned_window_anchor;
pub mod platform_window;
pub mod platform_window_delegate;
pub mod url_canon_path;
pub mod url_canon_relative;
pub mod url_idna_icu;
pub mod url_parse_file;
