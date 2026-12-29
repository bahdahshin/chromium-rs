// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `media/filters/offloading_video_decoder.h`,
//! `media/filters/offloading_video_decoder.cc`,
//! `media/filters/davxd_video_decoder_base.h`,
//! `media/filters/davxd_video_decoder_base.cc` and
//! `media/gpu/h264_ratectrl_rtc.h`, `media/gpu/h264_ratectrl_rtc.cc`.
//!
//! The unit tests of `offloading_video_decoder_unittest.cc` and of
//! `h264_ratectrl_rtc_unittest.cc` are covered in part, see below.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `OffloadingVideoDecoder::Initialize`, `Decode`, `Reset`,
//!   `GetMaxDecodeRequests`, and the destructor's `DeleteSoon`. These run the
//!   wrapped decoder on another task pool. That needs the decoder and its
//!   frames to move to another thread, and the Rust `VideoDecoder` uses `Rc`
//!   for its callbacks and frames (`OutputCb` is `Rc<dyn Fn>`). The task queue
//!   of `chromium-base` also runs on one thread only. The crate has the
//!   `OffloadableVideoDecoder` trait, the `CancellationHelper` and the
//!   constructor, and the `OffloadingVideoDecoder` type is not a `VideoDecoder`.
//! - Logging: `DVLOG`, `DLOG` and the log of `LogDecoderMessage`, as logging is
//!   left out. The functions that only build log text are public, so that a
//!   logger can use them.
//! - Sequence checks (`DCHECK_CALLED_ON_VALID_SEQUENCE`, `DETACH_FROM_SEQUENCE`).
//!   The Rust values are used on one thread, as their owners are.
//! - The `DCHECK`s are `debug_assert!`s.
//!
//! ## Tests not ported
//!
//! - `offloading_video_decoder_unittest.cc`: `NoOffloadingTooSmall`,
//!   `NoOffloadingDifferentCodec`, `NoOffloadingHasEncryption`, `Offloading`,
//!   `OffloadingAfterNoOffloading`, `InitializeWithoutDetach`,
//!   `ParallelizedOffloading` and `ParallelizedOffloadingResetAbortsDecodes`.
//!   All of them call `OffloadingVideoDecoder::Initialize`, `Decode` or
//!   `Reset`, which are not ported (see above). The cancellation of the
//!   `CancellationHelper` is tested in `offloading_video_decoder::tests`.
//! - `h264_ratectrl_rtc_unittest.cc`: `RunBasicRateCtrlRTCTest` is ported as
//!   `h264_ratectrl_rtc::tests::run_basic_rate_ctrl_rtc_test`, and the checks
//!   of its `SetUp` are in `set_up_configuration_comparisons`.
//!
//! ## Differences from the C++
//!
//! - `DavXdVideoDecoderBase` is split into [`davxd_video_decoder_base::DavXdVideoDecoderBase`]
//!   (the state and the helpers), the [`davxd_video_decoder_base::DavXdCodec`]
//!   trait (the virtual hooks), and [`davxd_video_decoder_base::DavXdVideoDecoder`],
//!   which implements `VideoDecoder`. The hooks get the base class.
//! - Picture memory is not a C pointer. Each picture is a range of a
//!   `FrameBufferPool` buffer, and the strides and plane offsets are offsets
//!   into that buffer. The codec library implements `DavXdPicture`.
//! - The C++ code reads Skia's AGTM parser and the `kHdrAgtmParseOldSyntax`
//!   feature when it applies the metadata of a picture, and it reads the process
//!   command line in `Initialize`. The Rust base class takes the parser, the
//!   value of the feature, the command line and the `TaskQueue` on which bound
//!   callbacks run, in its constructor.
//! - The Rust `VideoFrame` copies the pixels of the planes it wraps, so the
//!   frame does not share the pool buffer. The buffer is still held until the
//!   frame is destroyed, as in C++, by a destruction observer.
//! - `H264RateCtrlRTC::create` returns a `Box`. Allocation failure aborts,
//!   where the C++ `new (std::nothrow)` returns null.
//! - The `H264RateCtrlRTC::FrameDropDecision` enum is a top-level type named
//!   `FrameDropDecision`.
//! - Arithmetic on dimensions and strides uses checked operations. Where the C++
//!   code overflows or fails a `checked_cast`, the Rust code returns `None` or
//!   panics as a CHECK does, and the functions say which.
//! - `ToVideoPixelFormat` and the decoders return `Unknown` for an unsupported
//!   bit depth, without the log.
//! - `RefCountedUV16Data` stores its values in native byte order, as the C++
//!   memory does, and the 8-bit and 16-bit fake chroma planes are both `Arc<[u8]>`.
//! - `ReleaseDecoderBuffer` drops the `Arc` of the input buffer.
//! - `AllocatePictureBuffer` returns `None` for an alignment of zero. The C++
//!   code takes the alignment modulo.
//! - The rate controller values that `H264RateCtrlRTC` converts to `i32` are
//!   saturated. The C++ `static_cast<int>` wraps.

pub mod davxd_video_decoder_base;
pub mod h264_ratectrl_rtc;
pub mod offloading_video_decoder;
