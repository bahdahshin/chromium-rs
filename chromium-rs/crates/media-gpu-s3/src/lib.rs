// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of Chromium's `media/gpu` files in slice s3:
//!
//! - `media/gpu/h264_decoder.h`: [`h264_decoder`].
//! - `media/gpu/h264_decoder.cc`: [`h264_decoder`].
//! - `media/gpu/media_gpu_export.h`: [`media_gpu_export`].
//!
//! # Not ported
//!
//! - Encrypted streams. `H264Decoder::SetStream` with an encrypted
//!   `DecoderBuffer` puts the decoder in the error state. The CENCv1
//!   slice-header path (`ProcessEncryptedSliceHeader`, the subsample split in
//!   `Decode`, and `full_sample_encryption`) is missing because `h264-parser`
//!   has no subsample or encrypted-stream parsing.
//! - AGTM HDR metadata from the user data T.35 SEI. There is no
//!   `SkHdrAgtmParser` implementation outside tests, so that SEI is ignored.
//! - Logging (`DVLOG`, `LOG`) and `DCHECK`s. Checks that can fail on stream
//!   data are handled by returning an error result instead.
//! - The gmock `MockH264Accelerator` that the C++ tests use. The Rust tests
//!   use their own accelerator.
//!
//! # Tests not ported
//!
//! No test in `media/gpu/h264_decoder_unittest.cc` is ported as is. The unit
//! tests in [`h264_decoder`] check some of the same functions with inline
//! values, but they do not reproduce these tests.
//!
//! Tests that read the `bear-*.h264` and other test data files (the data
//! files are not in the repository): `DecodeSingleFrame`, `SkipNonIDRFrames`,
//! `DecodeProfileBaseline`, `Decode10BitStream`,
//! `OutputPictureFailureCausesDecodeToFail`, `DecodeProfileHigh`,
//! `DenyDecodeNonYUV420`, `SwitchBaselineToHigh`, `SwitchHighToBaseline`,
//! `SwitchYUV420ToNonYUV420`, `ParseEncryptedSliceHeaderRetry`,
//! `SubmitFrameMetadataRetry`, `SubmitSliceRetry`, `SubmitDecodeRetry`,
//! `SetStreamRetry`, `UnvalidatedFirstMbInSliceReachesAccelerator`.
//!
//! Tests that use encrypted streams (not ported): `DecodeSingleEncryptedFrame`,
//! `SetEncryptedStream`.
//!
//! Tests that build their bitstreams with `H26xAnnexBBitstreamBuilder`. The
//! helper is in `media/filters/h26x_annex_b_bitstream_builder.cc`, and no crate
//! ports it yet:
//! `HandleLargeFrameNumGap`, `HandleNormalFrameNumGap`, `IgnoreUnreferencedSPS`,
//! `InvalidCropRectResetsToPicSize`, `OverflowPicOrderCntDoesNotCrash`,
//! `DecRefPicMarkingBitSize`.
//!
//! Tests that set a reference-list modification with a long-term picture
//! number: `ModifyReferencePicList_CompactionTime`,
//! `ModifyReferencePicList_CompactionWithNullEntry`,
//! `ModifyReferencePicList_CompactionWithInterspersedNullsAndDuplicates`. The
//! test hooks exist here, but `H264ModificationOfPicNum` in `h264-parser` keeps
//! its value private, and only the parser sets it, so a test cannot build that
//! entry.
//!
//! # Differences from the C++
//!
//! - `H264Decoder` does not hold an `H264Parser`. The parser in `h264-parser`
//!   borrows the stream, so the decoder keeps the SPS and PPS NAL units it has
//!   parsed, and each `decode` call replays them into a fresh parser. The
//!   parsed values are the same.
//! - Reference lists use `Option<H264PictureRef>` entries. A C++ `nullptr`
//!   entry is `None`.
//! - Accelerator methods return [`h264_decoder::H264AcceleratorStatus`], and
//!   the accelerator is passed as `Box<dyn H264Accelerator>`. Pictures are
//!   `Rc<RefCell<H264Picture>>` instead of `scoped_refptr`.
//! - Sorting uses the stable `sort_by_key`. C++ `std::sort` is not stable, so
//!   the order of pictures with equal keys can differ. Valid streams do not
//!   have equal keys in these lists.
//! - Bad stream data always gives an error result or `false` here.
//! - Pointer offsets into the stream are computed as `usize` offsets from the
//!   start of the stream buffer. No `unsafe` is used.
//!
//! ## State
//!
//! This crate has not been accepted, because the decoding of encrypted streams
//! and nine C++ tests are missing.

pub mod h264_decoder;
pub mod media_gpu_export;
