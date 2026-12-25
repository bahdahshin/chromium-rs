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
//! - `dbus/exported_object.h`, `dbus/exported_object.cc`:
//!   [`exported_object::ExportedObject`]. The bus calls are in
//!   [`exported_object::ExportBus`], which the caller implements. The C++ task
//!   runners are the `post_to_*` methods of that trait.
//! - `skia/ext/skcolorspace_primaries.h`, `skia/ext/skcolorspace_primaries.cc`:
//!   [`skcolorspace_primaries`]. The skcms calls are in
//!   [`skcolorspace_primaries::Skcms`], which the caller implements.
//!   `FractionGamutCovered` uses `geometry::fraction_triangle_covered`, a port
//!   of `skia/ext/geometry.cc` that is not in this slice.
//! - `skia/ext/skia_utils_base.h`, `skia/ext/skia_utils_base.cc`:
//!   [`skia_utils_base`]. The pickle readers and writers use
//!   `chromium_base::pickle`. `SkData` is a byte slice, and `SkPixmap` is
//!   [`third_party_api::skia::Bitmap`]. The bitmap conversion
//!   `SkBitmapToN32OpaqueOrPremul` is the [`skia_utils_base::ReadPixels`] trait,
//!   which the caller implements.
//!
//! ## Not ported
//!
//! - `skia/ext/rgba_to_yuva.h`, `skia/ext/rgba_to_yuva.cc`: the conversion
//!   works on Skia surfaces, pixmaps and YUVA planes, which are not in
//!   `third-party-api`. The `.cc` file is not in any slice.
//! - `dbus/string_util.cc`: `IsValidObjectPath` is kept as a private function in
//!   `object_path.rs`, so that the object path check works. The file itself is
//!   in no slice.
//! - `skia/ext/geometry.cc`: only `FractionTriangleCovered` is ported, in
//!   `geometry.rs`, because `FractionGamutCovered` needs it. The rest of the file
//!   is in no slice.
//! - `skia/ext/skia_utils_base.cc`: `SkColorTypeWithAlpha` takes
//!   `SkColorTypeIsAlwaysOpaque` as a parameter, because that inline function
//!   is in Skia, which is not in this checkout.
//! - Destructors that are only defaults, and `operator==` and `operator!=` on
//!   the primaries, are left to the derived `PartialEq`, `Clone` and `Drop`.
//!
//! ## Tests not ported
//!
//! - `dbus/exported_object_unittest.cc`: `ExportedObjectTest.NotSendingResponseCrash`
//!   is a death test, and the crash is not ported. `SendFailureForShortLivedObject`
//!   is ported in `exported_object_tests.rs` against the in-memory bus there.
//! - `dbus/message_unittest.cc` needs a libdbus implementation, and this crate
//!   does not ship one. The message code can be tested once a caller supplies one.
//! - `skia/ext/rgba_to_yuva_unittest.cc` is not ported, because
//!   `skia/ext/rgba_to_yuva.cc` is not ported.
//! - `skia/ext/skcolorspace_primaries_unittest.cc`: `PrimariesD65` and
//!   `PrimariesD50` need `toXYZD50()` of skcms, and `FractionGamutCovered` with
//!   the `SkColorSpace` overloads needs `SkColorSpace::MakeRGB()`. No crate in
//!   this workspace implements either, so only the [`skcolorspace_primaries::Skcms`]
//!   trait is there. `FractionGamutCovered` is ported with the named primaries
//!   and the degenerate gamuts, but its `SkColorSpace` overload cases are not.
//! - `skia/ext/skia_utils_base_unittest.cc`: the death tests (`SkPixmapRow32OutOfRange`
//!   and the others) are not ported, because the port does not abort on those
//!   inputs. The other tests are in `skia_utils_base.rs`.
//!
//! ## Differences from the C++
//!
//! - libdbus is behind [`libdbus::LibDbus`]. Its handles are associated types,
//!   and the message types take the implementation as a type parameter.
//! - `CHECK` on a result of libdbus, or on a caller's argument, does nothing
//!   where the C++ aborts. Argument checks that fail leave the value unchanged.
//!   For example, an invalid object path is not appended. The exceptions are
//!   the `LOG(FATAL)` and `CHECK` of the exported object, which abort as in C++
//!   (see [`exported_object`]).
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
//! - `SkPixmap` is an owned [`third_party_api::skia::Bitmap`]. `MakeSkPixmap`
//!   copies the pixels, and the `as_writable_byte_span` and row functions take
//!   `&mut`, because safe Rust cannot alias the caller's buffer.
//!   `SkPixmapRow32` returns a copy of the row, and `SkPixmapWritableRow32` takes
//!   a closure that changes the copy, which is written back.
//! - `SkFontStyle` keeps its weight, width and slant as read, since the Skia
//!   constructor that may clamp them is not in this checkout.
//! - In the exported object, a missing bus connection drops the reply, as the
//!   C++ code does. A signal whose message is missing is not sent. The C++
//!   code would crash on that null.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod error;
pub mod exported_object;
#[cfg(test)]
#[allow(clippy::expect_used)]
mod exported_object_tests;
pub(crate) mod geometry;
pub mod libdbus;
pub mod message;
pub mod object_path;
pub mod skcolorspace_primaries;
pub mod skia_utils_base;
