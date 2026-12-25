// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `dbus/` and `skia/ext/` files, as far as this slice goes.
//!
//! ## C++ files covered
//!
//! - `dbus/error.h`, `dbus/error.cc`: [`error::Error`].
//! - `dbus/object_path.h`, `dbus/object_path.cc`: [`object_path::ObjectPath`].
//! - `dbus/message.h`, `dbus/message.cc`: [`message`]. libdbus itself is not
//!   ported. The calls that the code makes are in [`libdbus::LibDbus`], which
//!   the caller implements.
//! - `skia/ext/skcolorspace_primaries.h`, `skia/ext/skcolorspace_primaries.cc`:
//!   [`skcolorspace_primaries`]. The skcms calls are in
//!   [`skcolorspace_primaries::Skcms`], which the caller implements.
//!   `FractionGamutCovered` uses `geometry::fraction_triangle_covered`, a port
//!   of `skia/ext/geometry.cc` that is not in this slice.
//! - `skia/ext/skia_utils_base.h`, `skia/ext/skia_utils_base.cc`: the string
//!   helpers in [`skia_utils_base`], and the bitmap conversion
//!   `SkBitmapToN32OpaqueOrPremul`. The conversion itself, `SkBitmap::readPixels`,
//!   is the [`skia_utils_base::ReadPixels`] trait, which the caller implements.
//!
//! ## Not ported
//!
//! - `dbus/exported_object.h`, `dbus/exported_object.cc`: the object works
//!   with `dbus::Bus` (`dbus/bus.h`, in slice dbus-s2) and its task runners,
//!   which are not ported. Nothing here stands in for them.
//! - `skia/ext/rgba_to_yuva.h`, `skia/ext/rgba_to_yuva.cc`: the conversion
//!   works on Skia pixmaps and YUVA planes, which are not in
//!   `third-party-api`.
//! - `skia/ext/skia_utils_base.cc`: the pickle readers and writers (`base::Pickle`
//!   is not in `chromium-base`), the `SkData` and `SkPixmap` conversions, and
//!   `SkColorTypeWithAlpha`. `SkColorTypeWithAlpha` needs Skia's
//!   `SkColorTypeIsAlwaysOpaque` for its default case, and that source is not in
//!   this checkout.
//! - `dbus/string_util.cc`: `IsValidObjectPath` is kept as a private function in
//!   `object_path.rs`, so that the object path check works. The file itself is
//!   in no slice.
//! - `skia/ext/geometry.cc`: only `FractionTriangleCovered` is ported, in
//!   `geometry.rs`, because `FractionGamutCovered` needs it. The rest of the file
//!   is in no slice.
//! - Destructors that are only defaults, and `operator==` and `operator!=` on
//!   the primaries, are left to the derived `PartialEq`, `Clone` and `Drop`.
//!
//! ## Tests not ported
//!
//! - `dbus/message_unittest.cc` and `dbus/exported_object_unittest.cc` need a
//!   libdbus implementation, and this crate does not ship one. The message
//!   code can be tested once a caller supplies one.
//! - `skia/ext/rgba_to_yuva_unittest.cc`, `skia/ext/skcolorspace_primaries_unittest.cc`
//!   and `skia/ext/skia_utils_base_unittest.cc` are not ported.
//!
//! ## Differences from the C++
//!
//! - libdbus is behind [`libdbus::LibDbus`]. Its handles are associated types,
//!   and the message types take the implementation as a type parameter.
//! - `CHECK` on a result of libdbus, or on a caller's argument, does nothing
//!   where the C++ aborts. Argument checks that fail leave the value unchanged.
//!   For example, an invalid object path is not appended.
//! - `DCHECK`s are left out. `LOG` and crash keys are left out.
//! - Strings are cut at the first NUL before libdbus sees them, as the C++
//!   `c_str()` does.
//! - `FractionTriangleCovered` takes its triangles by value and keeps the
//!   clipped polygon in a `Vec`. The C++ code uses a fixed array of 8 points.
//! - Array reads copy the elements into a `Vec`. The C++ code returns a span into
//!   the message.
//! - `PopFileDescriptor` returns the descriptor as an `i32`, not a
//!   `base::ScopedFD`. Safe Rust cannot own a raw descriptor, so the caller
//!   closes it.
//! - A protocol buffer is serialized with `encode()`, which cannot fail, so
//!   `AppendProtoAsArrayOfBytes` always returns true.
//! - Doubles are printed with Rust's shortest form, which can differ from
//!   the C++ output for very large or very small values, and for NaN.
//! - `SkColorSpace` is a plain value in `third-party-api`, so it never fails
//!   `toXYZD50`, and `SkColorSpaceToString` has no failure path.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod error;
pub(crate) mod geometry;
pub mod libdbus;
pub mod message;
pub mod object_path;
pub mod skcolorspace_primaries;
pub mod skia_utils_base;
