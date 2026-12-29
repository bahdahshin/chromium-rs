// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these files of `components/viz/common` and `components/onc`:
//!
//! - `components/viz/common/resources/shared_image_format.h` and `.cc`, in
//!   `shared_image_format.rs`
//! - `components/viz/common/resources/shared_image_format_utils.h` and `.cc`, in
//!   `shared_image_format_utils.rs`
//! - `components/viz/common/vertical_scroll_direction.h`, in
//!   `vertical_scroll_direction.rs`
//! - `components/onc/onc_constants.h` and `.cc`, in `onc_constants.rs`
//!
//! The Linux and ChromeOS side is ported. Each module has the same name as its
//! C++ file.
//!
//! ## Not ported
//!
//! - The mojo traits `StructTraits` and `UnionTraits` that are friends of
//!   `SharedImageFormat`. They belong to the mojo bindings.
//! - The `LOG`, `DLOG` and `CHECK` messages. The `CHECK`s are answered as
//!   described under "Differences from the C++".
//! - The Apple-only code: the `CoreVideo` include, the Apple-only native buffer
//!   formats BGRX_8888 and RGBX_8888, and the Apple case of
//!   `IsOddSizeMultiPlanarBuffersAllowed`. Their conditions are false on Linux
//!   and ChromeOS, so they are left out, and `IsOddSizeMultiPlanarBuffersAllowed`
//!   returns false.
//! - The Android code of `SharedImageFormat::N32Format`. Android uses RGBA_8888
//!   there, and Linux and ChromeOS use BGRA_8888.
//! - The GLES2 includes, which declare nothing used here.
//! - `DCHECK`s are `debug_assert!`s, and tracing is left out.
//!
//! ## Tests not ported
//!
//! - None. Every test in `shared_image_format_unittest.cc` and
//!   `shared_image_format_utils_unittest.cc` is in `#[cfg(test)]` modules, with
//!   the same inputs and expected values. The ETC1 overflow test picks its
//!   expected value by `target_pointer_width` where the C++ uses `sizeof`.
//!
//! ## Differences from the C++
//!
//! - `CHECK` on the caller's format or plane index does not crash here. The
//!   function returns `None`, `false` or `0` instead, and does nothing else.
//!   This covers `SetPrefersExternalSampler`, `ClearPrefersExternalSampler`,
//!   `ToClosestSkColorType`, `BytesPerPixel`, the shared memory row size and
//!   `SkColorTypeToSinglePlaneSharedImageFormat`.
//! - The accessors that C++ answers with a `DCHECK` and a read of the union
//!   (`plane_config`, `subsampling`, `channel_format`, `NumChannelsInPlane`,
//!   `GetSubsamplingScale`, and `MultiplanarStorageBytesPerChannel`) return
//!   `Option`. The unknown format, `SharedImageFormat::default()`, has no
//!   planes, so `NumberOfPlanes` is 0 and the estimated size is 0.
//! - `SharedImageFormat` is an enum inside, not a union. Its equality and
//!   ordering are the same as the C++ ones. The Ozone flag
//!   `prefers_external_sampler` is part of the format, as on Linux, but not of
//!   its equality.
//! - `ToString()` is `Display`, so `to_string()` gives the same text.
//! - `SinglePlaneFormat` and `MultiPlaneFormat` are unit structs with associated
//!   constants. `SinglePlaneFormat::ALL` is `kAll`.
//! - Skia's `kR16_float_SkColorType` is not in `third_party_api`'s `ColorType`.
//!   `SkColorType` in `shared_image_format_utils` has a variant for it.
//! - `SharedImageFormatUMA` is `SharedImageFormatUma`. Its values are the C++
//!   values, which are persisted to logs.
//! - `k8021X` is `_8021X`, because a Rust name cannot start with a digit.
//! - The C++ `ONCSource` is `OncSource`.

pub mod onc_constants;
pub mod shared_image_format;
pub mod shared_image_format_utils;
pub mod vertical_scroll_direction;
