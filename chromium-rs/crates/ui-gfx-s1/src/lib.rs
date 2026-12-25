// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these files of `ui/gfx`:
//!
//! - `geometry/`: `size.h`, `size.cc`, `size_f.h`, `point.h`, `point.cc`,
//!   `point_f.h`, `point_conversions.h`, `vector2d.h`, `vector2d_f.h`,
//!   `insets_outsets_base.h`, `insets_outsets_f_base.h`, `insets.h`,
//!   `insets_f.h`, `outsets.h`, `outsets_f.h`
//! - `range/range.h` and `range/range.cc`
//! - `image/image.h`, `image/image.cc` and `image/image_skia.h`
//! - `extension_set.h`, `ca_layer_result.h`, `frame_data.h`,
//!   `gpu_fence_handle.h`, `vsync_provider.h`, `presentation_feedback.h`,
//!   `surface_origin.h`, `buffer_types.h`, `native_ui_types.h`
//! - `chrome/app/chrome_dll_resource.h`
//!
//! The image classes need some files that are not in this slice. They are ported
//! here so that the image classes work: `image/image_skia.cc`,
//! `image/image_skia_rep_default.h` and `.cc` (the bitmap kind only, see below),
//! `image/image_skia_source.h` and `.cc`, `image/image_internal.h` and `.cc`,
//! `image/image_png_rep.h` and `.cc`, the PNG helpers of `image/image_generic.cc`,
//! and `ui/base/resource/resource_scale_factor.h` and `.cc`. Their code is in
//! `image_skia.rs`, `image_skia_rep.rs`, `image_skia_source.rs`, `image.rs` and
//! `resource_scale_factor.rs`.
//!
//! ## Not ported
//!
//! - Apple and platform code: `RepresentationType::Cocoa` and `CocoaTouch`
//!   and their conversions, and the `.mm` code. The enum values exist, but this
//!   crate never makes those representations.
//! - The `ImageSkiaRep` kind that is backed by a `cc::PaintRecord`: its
//!   constructor from a paint record, `GetPaintRecord`, `paint_image` and
//!   `has_paint_image`. `cc` is not ported.
//! - Skia's resampler, `skia::ImageOperations::Resize` with Lanczos3, and the PNG
//!   codec, `gfx::PNGCodec`. They are the traits `ImageResizer` and `ImageCodec`
//!   (`ImageCodec` is in `third-party-api`, and `ImageResizer` is in `services`).
//!   The caller installs them with `services`. Without
//!   them, scaling an image gives a null rep, and PNG data does not decode.
//! - `Image::Image(UIImage*)`, `Image::Image(NSImage*)` and the conversions to
//!   them: they are only declared on Apple.
//! - Windows, macOS, iOS and Android code in `native_ui_types.h`: the `NativeView`
//!   and `NativeWindow` classes of macOS, the `NativeEvent` variants of iOS and
//!   Android, `IAccessible`, `HWND` and `ANativeWindow`.
//! - Windows, macOS, iOS and Android functions of the files above, such as
//!   `Size::ToSIZE` and `Point::ToCGPoint`. They are marked other-system in
//!   PORTED.tsv.
//! - The Apple-only fields of `FrameData` and `PresentationFeedback`.
//! - `ToString` of `SizeF`, `PointF`, `Vector2dF` and the insets. Their `%g`
//!   formatting is in .cc files that are not in this slice.
//! - Declared functions whose bodies are in .cc files outside this slice:
//!   `InsetsF::ToOutsets`, the `ScaleToCeiledInsets` family, `ToCeiledInsets`,
//!   `MakeExtensionSet`, `MakeExtensionString`, `GpuFenceHandle::Clone`,
//!   `GpuFenceHandle::Release` and `GetAndClearNumberOfClones`,
//!   and `PrintTo` and `WriteIntoTrace`, which are test and tracing support.
//! - `range/range_f.h`, so `RangeF` does not exist here.
//! - Tracing (`TRACE_EVENT0`) and the `DCHECK`s, which are not built in release
//!   builds.
//!
//! ## Tests not ported
//!
//! - `image/image_unittest.cc`, not ported: `CreateExtractPNGBytes`,
//!   `MultiResolutionImageSkiaToPNG`, `MultiResolutionPNGToImageSkia`,
//!   `PreferDownscaleToUpscale`, `Copy_PreservesRepresentation` and
//!   `Copy_PreventsDuplication`, which need a real PNG codec, and
//!   `MultiResolutionPNGToPlatform`, `PlatformToPNGEncodeAndDecode`,
//!   `PNGEncodeFromSkiaDecodeToPlatform`, `PNGEncodeFromPlatformDecodeToSkia`,
//!   `PNGDecodeToPlatformFailure`, `SkiaToPlatform`, `PlatformToSkia`,
//!   `PlatformToPlatform`, `CheckSkiaColor`, `SkBitmapConversionPreservesOrientation`,
//!   `SkBitmapConversionPreservesTransparency`, `Assign` and `MoveAssign`, which
//!   use a platform image.
//! - `image/image_unittest.cc`, ported with changes: `EmptyImageFromEmptyPlatformImage`,
//!   `Copy` and `Move` without their platform lines. `Copy_PreservesBackingStore`
//!   compares the pixels, not the pixel pointers. `ImageNo1xToPNG` gives its PNG
//!   bytes as fixed bytes, since the test never decodes them and there is no
//!   encoder. `PNGDecodeToSkiaFailure` installs a codec that rejects all data.
//! - The tests in this crate use a fake resampler, which makes blank bitmaps of
//!   the right size. They check sizes, not the pixels of a resampled image.
//! - `image/image_skia_unittest.cc`: `EmptyOnThreadTest`, `StaticOnThreadTest`
//!   and `SourceOnThreadTest`. They are only built with `DCHECK`s on, and they
//!   test the sequence checks, which `Rc` replaces (see below).
//! - `insets_unittest.cc`: the tests that use `Rect`, the `ScaleTo...Insets`
//!   functions and `ToString`.
//! - `insets_f_unittest.cc`: the `ToString` and `ToOutsets` tests.
//! - `point_f_unittest.cc`, `size_f_unittest.cc` and `vector2d_f_unittest.cc`:
//!   the `ToString` tests.
//! - `range_unittest.cc`: the tests of `RangeF`.
//!
//! ## Differences from the C++
//!
//! - Setters return `&mut Self`, so they chain as in C++. Operators are the
//!   Rust operator traits.
//! - C++ overloads with one scale factor have the `scale` or `scale_xy` names
//!   for methods, and a `_uniform` suffix for free functions.
//! - Where the C++ CHECKs and aborts, this port returns `Option` or `bool`,
//!   because panics are not allowed here. This applies to `Size::get_area`,
//!   `Range::try_new`, `Range::at_position`, `Range::set_start`,
//!   `Range::set_end`, `Range::to_int_vector`, `ImageSkia::create_from_bitmap`,
//!   `ImageSkia::create_from_1x_bitmap` (a bitmap that is not N32),
//!   `ImageSkiaRep::from_bitmap`, `Image::create_from_1x_bitmap` and the
//!   resource scale functions. Where the C++ aborts on a null image or a missing
//!   representation, the method returns a null value or `None`.
//! - `Range` takes and returns `usize` at the API, and stores `u32` bounds.
//! - `InsetsOutsetsBase` and `InsetsOutsetsFBase` are written as macros, not as
//!   the C++ template with CRTP.
//! - Negating an integer edge with `Insets::to_outsets` and `Outsets::to_insets`
//!   wraps, as the C++ does in practice. Negation through `ClampedNumeric`
//!   saturates.
//! - `base::ClampFloor`, `ClampCeil` and `ClampRound` are `as` casts, which
//!   saturate, and NaN becomes 0.
//! - Free functions `to_ceiled_size` and the other `size_conversions.h`
//!   functions are private in `size.rs`, since their .cc is not in this slice.
//! - `PresentationFeedback::failure` takes a `Clock`, because there is no
//!   process clock in `chromium-base`.
//! - `GpuFenceHandle` holds `Option<Arc<OwnedFd>>`. Its copy and move rules
//!   are not modeled.
//! - `VSyncProvider` is a trait. Its callback is a boxed `FnOnce`.
//! - `ExtensionSet` is a `BTreeSet<&str>`. `has_extension` takes `&str`, so the
//!   C++ array overload is not needed.
//! - `NativeHandle<T>` holds a pointer's address, and is never dereferenced. The
//!   `native_ui_types` aliases take the other crate's type as a parameter, so
//!   this crate does not depend on `aura` or `ui`.
//! - `ImageSkia`, `Image` and their storage are `Rc`, not thread-safe reference
//!   counts. They cannot leave the thread that made them. So the C++ sequence
//!   checks are not needed. `SetReadOnly` and `MakeThreadSafe` keep their state
//!   changes, but another thread cannot get the image.
//! - `ImageSkia::get_representation` returns the rep by value, not a reference.
//!   The rep shares its pixels with the image, as the C++ copy does.
//! - `Image::to_sk_bitmap` returns a shared `Rc<Bitmap>`. `Image::as_bitmap`
//!   returns a copy of the pixels, not a shared one.
//! - Moving an `Image` or `ImageSkia` is `std::mem::take`, which leaves the
//!   source empty as the C++ move does.
//! - The source of an `ImageSkia` is taken out while it runs, so a call from
//!   inside the source sees no source. Calls that only read the stored reps still
//!   work. The C++ would see the source. A source that deletes its own image is
//!   an edge case that is not modelled.
//! - `ImageSkiaSource` takes `&mut self`, as the C++ virtual method is not const.
//! - `ImageSkia::is_uniquely_owned` is `false` for a null image. The C++ crashes.
//! - The supported resource scale factors start unset. The functions that would
//!   CHECK return `None`. Then `ImageSkia` resamples from the requested scale.
//!   The C++ aborts.
//! - `std::sort` in `set_supported_resource_scale_factors` may order equal scales
//!   either way. This port keeps the order given.
//! - The skia resampler and the PNG codec are installed per thread with
//!   `services::set_image_resizer` and `services::set_png_codec`. Without them,
//!   the resample gives a null rep and decoding gives an error image.
//! - `Image` holds `ImagePngRep` data as `Rc<[u8]>`, not `RefCountedMemory`.
//!   `Image::create_from_1x_png_bytes` copies the bytes.
//! - `ImageSkiaStorage` takes its source out while the source runs, so a source
//!   that looks up its own image sees no source and does not fetch. The C++ calls
//!   the source again. A source that deletes itself while it runs stays deleted.
//! - `SetToMin`, `SetToMax`, `std::min` and `std::max` on floats: `f32::min` and
//!   `f32::max` ignore a NaN operand, where `std::min` and `std::max` keep the
//!   first one. Only a NaN coordinate can show this.

pub mod buffer_types;
pub mod ca_layer_result;
pub mod chrome_dll_resource;
pub mod extension_set;
pub mod frame_data;
pub mod geometry;
pub mod gpu_fence_handle;
pub mod image;
pub mod image_skia;
pub mod image_skia_rep;
pub mod image_skia_source;
pub mod native_ui_types;
pub mod presentation_feedback;
pub mod range;
pub mod resource_scale_factor;
pub mod services;
pub mod surface_origin;
pub mod vsync_provider;
