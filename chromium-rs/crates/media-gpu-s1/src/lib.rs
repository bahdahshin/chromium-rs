// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `media/gpu` in slice s1.
//!
//! ## C++ files
//!
//! - `media/gpu/accelerated_video_decoder.h`: [`accelerated_video_decoder`]
//! - `media/gpu/av1_builder.h` and `.cc`: [`av1_builder`]
//! - `media/gpu/av1_picture.h` and `.cc`: [`av1_picture`]
//! - `media/gpu/codec_picture.h` and `.cc`: [`codec_picture`]
//! - `media/gpu/exponential_moving_average.h` and `.cc`: [`exponential_moving_average`]
//! - `media/gpu/frame_size_estimator.h` and `.cc`: [`frame_size_estimator`]
//! - `media/gpu/gpu_video_encode_accelerator_helpers.h` and `.cc`: [`gpu_video_encode_accelerator_helpers`]
//! - `media/gpu/h264_dpb.h` and `.cc`: [`h264_dpb`]
//! - `media/gpu/h264_rate_control_util.h` and `.cc`: [`h264_rate_control_util`]
//! - `media/gpu/windows/av1_guids.h`: Windows only, not ported.
//!
//! The unit tests that are ported are in the modules and in `av1_builder_tests`.
//!
//! ## Not ported
//!
//! - `media/gpu/windows/av1_guids.h` is Windows only. It only includes
//!   Windows headers, so nothing is ported.
//! - libgav1 (`third_party/libgav1`) is not ported. [`libgav1`] has the enum
//!   values and the two HDR metadata structs that the AV1 builder uses. The OBU
//!   parser and the decoder state are not ported, and nothing here needs them.
//! - `H264Picture::AsV4L2H264Picture`, `AsVaapiH264Picture` and
//!   `AsD3D11H264Picture` return the picture subclasses of other slices. No
//!   crate has those types, so these three functions are missing.
//! - `AV1Picture` has the libgav1 frame header as the type parameter `H`,
//!   because no crate ports `ObuFrameHeader`.
//! - The `LOG` and `DLOG` calls, tracing and `DVLOG` are left out, as the
//!   chromium-base stand-in says.
//!
//! ## Tests not ported
//!
//! `av1_builder_unittest.cc` checks the packed bits by parsing them with the
//! libgav1 OBU parser (`libgav1::ObuParser`, `BufferPool`, `DecoderState`).
//! No crate has that parser, so these tests are not ported:
//!
//! - `BuildFrameOBU`, `BuildFrameOBUWithSegmentation`
//! - `BuildSeqHeaderWithColorConfigProfile0`, `...Profile1`, `...HDR10ColorConfig`,
//!   `...HLGColorConfig`, `...Profile2`
//! - `BuildHDRMetadataOBUs`
//! - `BuildFrameOBUWithQuantizationParams`, `BuildFrameOBUWithLoopFilter`,
//!   `BuildFrameOBUWithCDEF`, `BuildFrameOBUWithTxMode`,
//!   `BuildFrameOBUWithLoopRestoration`
//! - `BuildFrameOBUWithMultiTile`, `BuildFrameOBURaisesTileGridToMinimum`,
//!   `BuildFrameOBUWithTileGridAboveMinimum`, `BuildFrameOBUWithTileGridAtMaximum`,
//!   `BuildFrameOBUWithFewerTilesThanLog2Implies`
//! - `BuildFrameOBUWithReferenceSelect`, `BuildFrameOBUWritesSkipModePresentWhenAllowed`,
//!   `BuildFrameOBUWithSuperresAndWarpedMotion`, `BuildFrameOBUIntraOnly`,
//!   `BuildFrameOBUWithoutSeparateUvDeltaQ`, `BuildFrameOBUCodedLossless`,
//!   `BuildFrameOBUCodedLosslessWithInferredVDeltaQ`, `BuildFrameOBUSwitchFrame`,
//!   `BuildFrameOBUErrorResilientInterFrame`
//!
//! The other tests of that file are ported in `av1_builder_tests`:
//! `AV1BitstreamBuilderOutstandingBits`, `AV1BitstreamBuilderWriteOBUHeader`,
//! `AV1BitstreamBuilderWriteTemporalOBUHeader`,
//! `AV1BitstreamBuilderAppendBitstreamBuffer`, `BuildSequenceHeaderOBU`,
//! `BuildTemporalSequenceHeaderOBU`, `GetTileInfoLimits`,
//! `BuildTileGroupPreambleIsEmptyForSingleTile` and
//! `WriteValueInLeb128FixedSizeTerminates`.
//!
//! The tests of the other ported files are ported in their modules:
//! `exponential_moving_average_unittest.cc`, `frame_size_estimator_unittest.cc`
//! and `h264_rate_control_util_unittest.cc`.
//!
//! ## Differences from the C++
//!
//! - Reference-counted pointers are `Rc<RefCell<..>>`: [`h264_dpb::H264PictureRef`]
//!   and [`av1_picture::AV1PictureRef`]. Lists of them are `Vec`s.
//! - `H264Picture::Vector` is [`h264_dpb::H264PictureVector`], and the C++
//!   iterators of `H264DPB` are `iter` and `iter_mut`. Rust has no nested types,
//!   so `AV1BitstreamBuilder::SequenceHeader`, `FrameHeader` and `TileInfoLimits`
//!   are `AV1SequenceHeader`, `AV1FrameHeader` and `AV1TileInfoLimits`.
//! - Subclasses of `CodecPicture`, `AV1Picture` and `H264Picture` are not in
//!   this crate. `AV1Picture::duplicate_with` takes the constructor of the
//!   duplicate, which replaces the virtual `CreateDuplicate`. The
//!   `AcceleratedVideoDecoder` virtual interface is a trait.
//! - `AV1Picture::Duplicate` copies the frame header and the common fields, as
//!   in C++, and does not copy `svc_generic`.
//! - `VEAEncodingLatencyMetricsHelper` records to the [chromium_base::metrics::Histograms] it is given.
//!   It does not use a global, and the C++ constructor has one more argument.
//! - `std::clamp`, `std::min` and `std::max` use the C++ comparisons, so they
//!   do not panic when the bounds are in the wrong order (see `cpp`).
//! - `FrameSizeEstimator` and `ExponentialMovingAverage` take `f32` values in
//!   place of `float`. Their arithmetic is done in `f32` as in C++.
//! - `GetFpsAllocation` returns an empty list where C++ hits NOTREACHED for
//!   more than three layers. `GetEncodeBitstreamBufferSize` with a zero frame
//!   rate returns the largest buffer size, where C++ divides by zero.
//! - `H264DPB::Delete` with a picture that is not in the DPB does nothing, after
//!   a debug assertion. C++ NOTREACHED logs and continues.
//! - `AV1BitstreamBuilder::Flush` consumes the builder. `Write` takes the
//!   bit count as `usize`. Values are not masked, as in C++.
//! - `H264SliceHeader::Type` is [`h264_dpb::H264SliceHeaderType`], because
//!   h264-parser has no such enum. `kRefListSize` is [`h264_dpb::REF_LIST_SIZE`].

pub mod accelerated_video_decoder;
pub mod av1_builder;
pub mod av1_picture;
pub mod codec_picture;
mod cpp;
pub mod exponential_moving_average;
pub mod frame_size_estimator;
pub mod gpu_video_encode_accelerator_helpers;
pub mod h264_dpb;
pub mod h264_rate_control_util;
pub mod libgav1;

#[cfg(test)]
mod av1_builder_tests;
