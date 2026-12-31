// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `media/filters/dav1d_video_decoder.h`,
//! `media/filters/dav1d_video_decoder.cc`,
//! `media/filters/dav2d_video_decoder.h`,
//! `media/filters/dav2d_video_decoder.cc`,
//! `media/filters/decrypting_media_resource.h`,
//! `media/filters/decrypting_media_resource.cc` and
//! `media/parsers/h265_poc.h`, `media/parsers/h265_poc.cc`.
//!
//! ## State
//!
//! This crate has not been accepted, because its last changes, which close a
//! decoder when it is dropped, have not been reviewed.
//!
//! ## Not ported
//!
//! - `OffloadingDav1dVideoDecoder` and `OffloadingDav2dVideoDecoder` are ported
//!   as the constructors `OffloadingDav1dVideoDecoder::new` and
//!   `OffloadingDav2dVideoDecoder::new`, which return the `OffloadingVideoDecoder`
//!   of `media-filters-s3`. In that crate, `OffloadingVideoDecoder` has no
//!   `VideoDecoder` implementation: its `Initialize`, `Decode` and `Reset` are
//!   not ported there. So the value that these constructors return is not a
//!   `VideoDecoder` yet.
//! - The library calls of dav1d and dav2d (`dav1d_open`, `dav1d_close`,
//!   `dav1d_send_data`, `dav1d_get_picture`, `dav1d_data_wrap`,
//!   `dav1d_data_unref`, `dav1d_picture_unref`, the settings defaults and the
//!   logger, and the same for dav2d). They are the traits
//!   [`dav1d_video_decoder::Dav1dLibrary`] and [`dav2d_video_decoder::Dav2dLibrary`].
//!   Their bindings are not in any crate. A binding closes its context in its
//!   `Drop`, or in `close`.
//! - `DAV1D_PICTURE_ALIGNMENT`, `DAV2D_PICTURE_ALIGNMENT` and `DAV2D_EOF` are in
//!   the headers of the libraries, which are not in the source tree. The bindings
//!   give them as [`dav1d_video_decoder::Dav1dLibrary::PICTURE_ALIGNMENT`],
//!   [`dav2d_video_decoder::Dav2dLibrary::PICTURE_ALIGNMENT`] and
//!   [`dav_common::GetPictureResult::Eof`].
//! - `DecryptingMediaResource` does not implement
//!   `media_base_s5::media_resource::MediaResource`. That trait hands out
//!   borrowed `&mut` streams, while the decrypting streams need shared handles.
//!   The wrapped resource gives shared handles through
//!   [`decrypting_media_resource::SharedStreams`], and the CDM gives its
//!   decryptor through [`decrypting_media_resource::DecryptorSource`].
//! - Logging (`DVLOG`) and the `DCHECK` of the constructor, which checks that
//!   the decryptor can always decrypt.
//!
//! ## Tests not ported
//!
//! `dav1d_video_decoder_unittest.cc` has 19 tests. All 19 are ported in
//! `dav1d_video_decoder::tests`, except one test and the hash checks of four
//! others:
//!
//! - `DecodeFrame_AgtmMetadata` is not ported. It reads
//!   `av1-I-frame-320x240-agtm`, and checks the AGTM metadata that Skia's parser
//!   gives the frame of that bitstream. The fake stream has no AGTM data.
//! - `DecodeFrame_Normal`, `DecodeFrame_8bitMono`, `DecodeFrame_10bitMono` and
//!   `DecodeFrame_12bitMono` are ported without their hash checks. Those compare
//!   the pixels of the frames that the real library decodes from
//!   `av1-I-frame-320x240` and `av1-monochrome-I-frame-320x240-{8,10,12}bpp`,
//!   which are not in the source tree. The format and size checks are ported.
//!   The mono tests also check that the U and V planes are the same.
//!
//! The other 14 tests are ported in full: `Initialize_Normal`,
//! `Reinitialize_Normal`, `Reinitialize_AfterDecodeFrame`,
//! `Reinitialize_AfterReset`, `DecodeFrame_SideDataHdrMetadata`,
//! `DecodeFrame_LargerWidth`, `DecodeFrame_Error`, `Reset_Initialized`,
//! `Reset_Decoding`, `Reset_EndOfStream`, `Destroy_Initialized`,
//! `Destroy_Decoding`, `Destroy_EndOfStream` and `FrameValidAfterPoolDestruction`.
//! `DecodeFrame_LargerWidth` and `DecodeFrame_Error` read `av1-I-frame-1280x720`
//! and `vp9-I-frame-320x240` in C++. The port uses a 1280 by 720 frame of the
//! fake stream format, and bytes of a VP9 frame that the fake library rejects.
//!
//! The C++ fixture also reads `av1-I-frame-320x240` into `i_frame_buffer_`, for
//! every test. The ported tests use a synthetic I-frame of the fake stream
//! format instead, and none of them checks its pixels.
//!
//! `dav2d_video_decoder_unittest.cc` has 22 tests, and all 22 are ported in
//! `dav2d_video_decoder::tests`. None of them reads a file: their bitstreams are
//! built in the C++ test, and the port builds the same data in the fake stream
//! format. The format checks, sizes, timestamps and side-data checks of the C++
//! tests are the checks of the Rust tests.
//!
//! `decrypting_media_resource_unittest.cc`: all six tests are ported in
//! `decrypting_media_resource::tests`: `ClearStreams`, `EncryptedStreams`,
//! `MixedStreams`, `OneDecryptingDemuxerStreamFailsInitialization`,
//! `BothDecryptingDemuxerStreamsFailInitialization` and `WaitingCallback`.
//!
//! `h265_poc_unittest.cc`: `PicOrderCnt` and `PicOrderCntInOrder` are ported in
//! `h265_poc::tests`.
//!
//! ## Differences from the C++
//!
//! - `Dav1dVideoDecoder` and `Dav2dVideoDecoder` are structs that hold a
//!   `DavXdVideoDecoder` of `media-filters-s3` with the codec. Their overrides
//!   forward to it. The codec implements `DavXdCodec` for `Dav1dCodec<L>` and
//!   `Dav2dCodec<L>`, and the base class is `DavXdVideoDecoderBase`.
//! - The picture type of a codec library implements `CodecPicture`, which is a
//!   `DavXdPicture` of `media-filters-s3`. Its allocation and release are the
//!   base class's functions.
//! - The input buffers are `Arc<DecoderBuffer>`, as the `VideoDecoder` trait
//!   takes them.
//! - The media-log messages of the decode errors leave out the description of the
//!   buffer (`AsHumanReadableString()` in C++).
//! - The fake library of the tests gives its pictures the alignment 64. That is
//!   a value of the fake, not the value of `DAV1D_PICTURE_ALIGNMENT` or
//!   `DAV2D_PICTURE_ALIGNMENT`, which are not in the source tree.
//! - `H265POC` is `H265Poc`. Its computation takes `&mut self`, as the C++
//!   updates the state of the previous reference picture.
//! - Integer arithmetic in the picture order count wraps around.
//! - `DecryptingMediaResource` holds the wrapped resource, the CDM and the
//!   decryptor source by reference or shared handle, not as raw pointers. Its
//!   callbacks are posted to the task queue given to its constructor.
//! - `Dav1dCodec::decode_buffer` and `Dav2dCodec::decode_buffer` return false
//!   when no context is open.

pub mod dav1d_video_decoder;
pub mod dav2d_video_decoder;
pub mod dav_common;
#[cfg(test)]
mod dav_test_support;
pub mod decrypting_media_resource;
pub mod h265_poc;
