// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of Chromium's `ui/gfx/codec`.
//!
//! ## Files ported
//!
//! - `ui/gfx/codec/jpeg_codec.h` and `jpeg_codec.cc`, in [`jpeg_codec`].
//! - `ui/gfx/codec/png_codec.h` and `png_codec.cc`, in [`png_codec`].
//! - `ui/gfx/codec/vector_wstream.h` and `vector_wstream.cc`, in
//!   [`vector_wstream`].
//!
//! The Skia parts that the files use are in [`skia`]: the image types as
//! small data types, and the Skia encoders and decoders as the trait
//! [`skia::SkiaCodecs`], which the caller supplies.
//!
//! ## Not ported
//!
//! - `ui/gfx/codec/codec_export.h`: the `CODEC_EXPORT` macro only sets symbol
//!   visibility, and has no meaning in Rust.
//! - The Skia encoders and decoders, `skia::IsRustyJpegEnabled()` and
//!   `SkPixmap::readPixels`: they are in Skia, and are the trait
//!   [`skia::SkiaCodecs`].
//!
//! ## Tests not ported
//!
//! - `jpeg_codec_unittest.cc` and `png_codec_unittest.cc` test the output of
//!   the real codecs, so they need Skia. Their parts that test this crate's
//!   own logic are ported with a fake [`skia::SkiaCodecs`]: the size limits,
//!   the choice of the rusty encoder and the options it gets, the comments,
//!   the discarding of transparency and the null bitmaps on failure.
//!   The tests that compare pixels or encoded bytes are not ported.
//!
//! ## Differences from the C++
//!
//! - The `CHECK` of the color type in the JPEG decoder is not a crash here: the
//!   decode fails.
//! - `PNGCodec::Encode` takes a slice of the input, not a raw pointer. The
//!   slice must hold all the rows, or the call fails.
//! - The DCHECKs are not ported. Their conditions are checked in tests where
//!   they are meaningful.
//! - The `FUZZING_BUILD_MODE_UNSAFE_FOR_PRODUCTION` build flag is the Cargo
//!   feature `fuzzing_build_mode_unsafe_for_production`.
//! - `PNGCodec::Comment` holds bytes, as `std::string` may.
//! - `SK_R32_SHIFT` and `SK_B32_SHIFT` are the little-endian values.
//! - The `ColorFormat` values are `Rgba`, `Bgra` and `SkBitmap`.

pub mod jpeg_codec;
pub mod png_codec;
pub mod skia;
pub mod vector_wstream;
