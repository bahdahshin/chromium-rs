// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `media/base` that are listed in the
//! slice `media-base-s8`.
//!
//! ## Files ported
//!
//! - `media/base/media_types.h` and `media_types.cc`: [`media_types`].
//! - `media/base/media_tracks.h` and `media_tracks.cc`: [`media_tracks`].
//! - `media/base/svc_scalability_mode.h`: [`svc_scalability_mode`].
//! - `media/base/video_decoder.h` and `video_decoder.cc`: [`video_decoder`].
//! - `media/base/video_encoder.h`: [`video_encoder`].
//! - `media/base/supported_types.h` and `supported_types.cc`:
//!   [`supported_types`]. The C++ process-wide caches are thread-local
//!   statics, see the differences below.
//! - `media/base/mime_util.h` and `mime_util.cc`: [`mime_util`]. The forwarding
//!   functions are ported over a trait, see below.
//! - `media/base/video_util.h` and `video_util.cc`: [`video_util`], for the
//!   geometry functions only.
//!
//! ## Not ported
//!
//! - `media/base/video_util.cc`: `ReadbackFormat`, the `LetterboxPlane`
//!   overloads, `CreateMemoryMappedFrame`, `ProcessAsyncMappingResult`,
//!   `FillYUV`, `FillYUVA`, `LetterboxVideoFrame`, `RotateVideoFrameToI420`,
//!   `ConvertToMemoryMappedFrame`, `ConvertToMemoryMappedFrameAsync`,
//!   `WrapAsI420VideoFrame`, `ReadbackTextureBackedFrameToMemorySync`,
//!   `ReadbackTexturePlaneToMemorySync`. They need the plane API of
//!   `VideoFrame` from media-base-s7, libyuv, shared memory, or GPU readback.
//! - `media/base/video_util.cc`: `VideoPixelFormatFromSkColorType`,
//!   `GetSkInfoForFormat`, `CreateFromSkImage`, `ToSkYUVAPlaneConfig`,
//!   `ToSkYUVASubsampling` and `GetYuvContantsForColorSpace`. No ported crate
//!   provides Skia types.
//! - `media/base/mime_util.cc`: `GetMimeUtil`. The singleton is the
//!   `internal::MimeUtil` of `mime_util_internal.cc`, which no slice ports.
//!   The caller provides an implementation of [`mime_util::MimeUtilInternal`].
//! - `media/base/mime_util_internal.cc` is in no slice and is not ported.
//!
//! ## Tests not ported
//!
//! - `media/base/video_util_unittest.cc`: the geometry tests are ported in
//!   `video_util`. `RotateVideoFrameToI420`, `LetterboxVideoFrame`,
//!   `WrapAsI420VideoFrame`, `GetSkInfoForFormat`,
//!   `VideoPixelFormatFromSkColorType` and
//!   `ConvertToMemoryMappedFrameSinglePlaneRgb` are not ported with the
//!   functions they test.
//! - `media/base/mime_util_unittest.cc`: not ported, because it tests
//!   `internal::MimeUtil`, which is not in this crate.
//! - `media/base/supported_types_unittest.cc`: ported in
//!   `supported_types_tests.rs` for the Linux build flags of this crate. The
//!   HEVC tests, the dav2d-enabled AV2 branch, and the Windows, Apple and
//!   Android tests are not ported.
//!
//! ## Differences from the C++
//!
//! - `base::CommandLine::ForCurrentProcess()` is not a global here.
//!   [`video_decoder::get_recommended_thread_count`] takes the command line as
//!   an argument.
//! - The MIME type and codec strings are `&str`. A caller that has bytes
//!   that are not UTF-8 must convert them before it calls this crate.
//! - `base::SysInfo::NumberOfProcessors()` is
//!   `std::thread::available_parallelism`, in
//!   [`video_decoder::number_of_processors`].
//! - Callbacks are `Box<dyn FnOnce>` or `Rc<dyn Fn>`, as in the other media
//!   slices.
//! - `VideoDecoder::OutputCB` and `VideoEncoder` output callbacks use
//!   `Rc<VideoFrame>` and `Rc<dyn Fn>` instead of `scoped_refptr`.
//! - `VideoType`'s `operator==` compares codec, profile, level and color space
//!   only, as in C++, so it implements `PartialEq` by hand.
//! - The static caches of `supported_types.cc` are `thread_local!` statics
//!   (`DECODER_VIDEO_PROFILE_CACHE`, `DECODER_AUDIO_TYPE_CACHE`,
//!   `ENCODER_VIDEO_PROFILE_CACHE`). Each thread has its own cache.
//! - The `supported_types` functions take the `MediaClient` as an optional
//!   argument (`SupportedTypesClient`) and the feature list as an argument,
//!   instead of reading process-wide state.
//! - `VideoEncoder` binds callbacks to the current loop through
//!   `VideoEncoderBase`, which holds the task queue.
//! - Build flags are fixed in code for a Linux desktop build. They are
//!   BUILD_USE_PROPRIETARY_CODECS=true, ENABLE_LIBVPX, ENABLE_LIBAOM,
//!   ENABLE_AV1_DECODER, ENABLE_FFMPEG_VIDEO_DECODERS and ENABLE_OPENH264 set,
//!   and ENABLE_DAV2D_DECODER, ENABLE_MOJO_AUDIO_DECODER,
//!   ENABLE_HEVC_PARSER_AND_HW_DECODER, PLATFORM_HAS_OPTIONAL_HEVC_* unset.

pub mod media_tracks;
pub mod media_types;
pub mod mime_util;
pub mod supported_types;
pub mod svc_scalability_mode;
pub mod video_decoder;
pub mod video_encoder;
pub mod video_util;
