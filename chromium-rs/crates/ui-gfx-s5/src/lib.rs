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
//! - `hdr_metadata.cc`: the constructor from a `skhdr::Metadata`, which needs
//!   the Skia class. `SetSerializedAgtm`, which needs the Skia AGTM parser.
//!   `SetExtendedRangeWithHeadroom`, which needs the default HDR reference
//!   white of Skia for an AGTM item that is not there yet.
//!   `GetWaylandReferenceLuminance`, which needs the Skia color space.
//!   `ToString`, which needs the `toString` of the Skia types.
//! - `generic_shared_memory_id.cc`: `GetGenericSharedGpuMemoryGUIDForTracing`,
//!   which needs a `MemoryAllocatorDumpGuid` made from a string. The hash of a
//!   pair with `base::HashInts`, which is not in `chromium-base`.
//! - `gpu_memory_buffer_handle.h` and `.cc`: the shared memory region, which is
//!   `base::UnsafeSharedMemoryRegion`. Its constructor, `region()`, `Clone` and
//!   the move out of the region. The `DXGIHandle` class, the Apple `IOSurface`
//!   parts and the Android hardware buffer, which are other systems.
//! - `platform_window.h`: `SetCursor`, which needs `ui::PlatformCursor`.
//!   `SetShape`, which needs `gfx::Transform`.
//! - `platform_window_delegate.h` and `.cc`:
//!   `GetWindowMaskForWindowShapeInPixels`, which needs `SkPath`.
//!   `GetOwnedWindowAnchorAndRectInDIP`, which needs `OwnedWindowAnchor`.
//!   The Fuchsia field `system_ui_overlap` of `BoundsChange`.
//! - `url_idna_icu.cc`: `CreateIDNA` and `GetUIDNA`, the ICU UTS 46 handle.
//!   The caller's [`third_party_api::icu::Idna`] implementation holds it. The
//!   ICU error filter of `IDNToASCII`, which needs the error bits of ICU.
//! - Windows, Apple, Android and Fuchsia code, marked `other-system` in
//!   `PORTED.tsv`.
//!
//! ## Tests not ported
//!
//! - The slice has no C++ unit tests for these files. The tests in this crate
//!   are written from the C++ code, with the expected values derived from it.
//!   They cover the path canonicalizer, the file URL parser, the IDNA
//!   wrapper, the HDR metadata and the shared memory id.
//!
//! ## Differences from the C++
//!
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
//! - `idn_to_ascii` takes the [`third_party_api::icu::Idna`] trait, which
//!   returns the ASCII name or `None`. The C++ ICU error filter is not here.
//! - `PlatformWindowDelegate` has an associated type `Event` for `ui::Event`,
//!   and `PlatformWindow` has no `PropertyHandler` base class. A Rust trait
//!   cannot derive from a struct, so an implementation holds one.
//! - `scoped_refptr<DisplayColorSpacesRef>` is `Arc`, and `std::u16string` is
//!   `&[u16]`.
//! - `OnStateUpdate` has no default, since the C++ default is `NOTREACHED`.
//! - `OnDisplayColorSpacesChanged` has an empty default. The C++
//!   `NOTIMPLEMENTED_LOG_ONCE` is not reproduced.
//! - `State::to_string_for_debug` prints the floats in Rust's shortest form,
//!   not in the C++ default of six significant digits.
//! - The C++ `CHECK`s of `GpuMemoryBufferHandle` return `Option`.
//! - `HDRMetadata` uses the `chromium-mojom` structs for the Skia types. They
//!   are the serialized form of those types. The comparisons follow the C++
//!   member order and `std::weak_order`.
//! - The `HDRMetadata` getters that CHECK return `Option`.

pub mod generic_shared_memory_id;
pub mod gpu_memory_buffer_handle;
pub mod hdr_metadata;
pub mod platform_window;
pub mod platform_window_delegate;
pub mod url_canon_path;
pub mod url_canon_relative;
pub mod url_idna_icu;
pub mod url_parse_file;
