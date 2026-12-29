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
//! This crate has not been accepted, because the two AV1 and AV2 decoders and
//! their 41 C++ tests are not ported.
//!
//! ## Not ported
//!
//! - The decoder classes `Dav1dVideoDecoder` and `Dav2dVideoDecoder`: their
//!   constructors and destructors, and the `VideoDecoder` and
//!   `DavXdVideoDecoderBase` overrides that the base class calls. The base class
//!   is `DavXdVideoDecoderBase` of `media-filters-s3`, but that crate's `lib.rs`
//!   declares no modules, so `davxd_video_decoder_base.rs` is not compiled and
//!   the type is not reachable from this crate. The codec part of each decoder
//!   is in [`dav1d_video_decoder`] and [`dav2d_video_decoder`]. It calls the base
//!   class through the [`dav_common::DavXdBase`] trait, and it takes its picture
//!   type as [`dav_common::CodecPicture`].
//! - `OffloadingDav1dVideoDecoder` and `OffloadingDav2dVideoDecoder`: they need
//!   `OffloadingVideoDecoder` of `media-filters-s3`. That type is not reachable
//!   for the same reason, and it is not a `VideoDecoder`.
//! - The library calls of dav1d and dav2d (`dav1d_open`, `dav1d_close`,
//!   `dav1d_send_data`, `dav1d_get_picture`, `dav1d_data_wrap`, `dav1d_data_unref`,
//!   `dav1d_picture_unref`, the settings defaults and the logger). They are the
//!   traits [`dav1d_video_decoder::Dav1dLibrary`] and
//!   [`dav2d_video_decoder::Dav2dLibrary`]. Their bindings are not in any crate.
//!   The releases of the library's objects are the methods `close`,
//!   `data_unref` and `picture_unref` of those traits. Their defaults drop the
//!   context and the input, and release the picture's memory through
//!   [`dav_common::CodecPicture::release_custom_picture`]. A binding overrides
//!   them only when the library needs more.
//! - The allocation of picture memory (`AllocateCustomPicture` and
//!   `ReleaseCustomPicture` of the base class) is the
//!   [`dav_common::CodecPicture`] trait. Its implementation is in the base
//!   class.
//! - `DAV1D_PICTURE_ALIGNMENT`, `DAV2D_PICTURE_ALIGNMENT` and `DAV2D_EOF` are
//!   in the headers of the libraries, which are not in the source tree. The
//!   bindings give them as [`dav1d_video_decoder::Dav1dLibrary::PICTURE_ALIGNMENT`],
//!   [`dav2d_video_decoder::Dav2dLibrary::PICTURE_ALIGNMENT`] and
//!   [`dav_common::GetPictureResult::Eof`].
//! - `DecryptingMediaResource` does not implement
//!   `media_base_s5::media_resource::MediaResource`. That trait hands out
//!   borrowed `&mut` streams, while the decrypting streams need shared handles.
//!   The wrapped resource gives shared handles through [`decrypting_media_resource::SharedStreams`],
//!   and the CDM gives its decryptor through [`decrypting_media_resource::DecryptorSource`].
//! - Logging (`DVLOG`) and the `DCHECK` of the constructor, which checks that
//!   the decryptor can always decrypt.
//!
//! ## Tests not ported
//!
//! - `dav1d_video_decoder_unittest.cc` and `dav2d_video_decoder_unittest.cc`:
//!   none of their tests is ported. Each test runs the decoder class, which is
//!   not reachable (see above). `dav1d_video_decoder_unittest.cc` reads
//!   Chromium's AV1 test streams, such as `av1-I-frame-320x240`, which are not
//!   in the source tree, and compares hex hashes of the frames that the real
//!   library outputs, which a fake library cannot reproduce.
//!   `dav2d_video_decoder_unittest.cc` builds its AV2 input in the test code
//!   (`BuildAv2SequenceHeaderObu` and `BuildAv2KeyframeObu`) and checks what the
//!   real library decodes from it. The tests are `Dav1dVideoDecoderTest`: `Initialize_Normal`, `Reinitialize_Normal`,
//!   `Reinitialize_AfterDecodeFrame`, `Reinitialize_AfterReset`,
//!   `DecodeFrame_Normal`, `DecodeFrame_8bitMono`, `DecodeFrame_10bitMono`,
//!   `DecodeFrame_12bitMono`, `DecodeFrame_AgtmMetadata`,
//!   `DecodeFrame_SideDataHdrMetadata`, `DecodeFrame_LargerWidth`,
//!   `DecodeFrame_Error`, `Reset_Initialized`, `Reset_Decoding`,
//!   `Reset_EndOfStream`, `Destroy_Initialized`, `Destroy_Decoding`,
//!   `Destroy_EndOfStream` and `FrameValidAfterPoolDestruction`; and
//!   `Dav2dVideoDecoderTest`: `Initialize_Normal`, `Initialize_UnsupportedCodec`,
//!   `Initialize_EncryptedConfigFails`, `Reinitialize_Normal`,
//!   `Reinitialize_AfterDecodeFrame`, `Reinitialize_AfterReset`,
//!   `DecodeFrame_Normal`, `DecodeFrame_OutOfBandExtraData`,
//!   `DecodeFrame_8bitMono`, `DecodeFrame_10bitMono`, `DecodeFrame_12bitMono`,
//!   `DecodeFrame_SideDataHdrMetadata`, `DecodeFrame_LargerWidth`,
//!   `DecodeFrame_Error`, `DecodeFrame_Timestamps`,
//!   `DecodeFrame_MissingTimestampFails`, `Reset_Initialized`, `Reset_Decoding`,
//!   `Reset_EndOfStream`, `Destroy_Initialized`, `Destroy_Decoding` and
//!   `Destroy_EndOfStream`.
//! - `decrypting_media_resource_unittest.cc`: ported in
//!   `decrypting_media_resource::tests`. Its six tests are `ClearStreams`,
//!   `EncryptedStreams`, `MixedStreams`, `OneDecryptingDemuxerStreamFailsInitialization`,
//!   `BothDecryptingDemuxerStreamsFailInitialization` and `WaitingCallback`.
//! - `h265_poc_unittest.cc`: `PicOrderCnt` and `PicOrderCntInOrder` are ported
//!   in `h265_poc::tests`.
//!
//! ## Differences from the C++
//!
//! - `H265POC` is `H265Poc`. Its computation takes `&mut self`, as the C++
//!   updates the state of the previous reference picture.
//! - Integer arithmetic in the picture order count wraps around.
//! - `DecryptingMediaResource` holds the wrapped resource, the CDM and the
//!   decryptor source by reference or shared handle, not as raw pointers. Its
//!   callbacks are posted to the task queue given to its constructor.
//! - `Dav1dCodec::decode_buffer` and `Dav2dCodec::decode_buffer` return false
//!   when no context is open. The C++ code has no such check.
//! - The codec of each decoder is `Dav1dCodec` and `Dav2dCodec`. They take the
//!   base class's calls as [`dav_common::DavXdBase`], and the output of a
//!   picture is `DavXdBase::output_decoded_picture`.

pub mod dav1d_video_decoder;
pub mod dav2d_video_decoder;
pub mod dav_common;
pub mod decrypting_media_resource;
pub mod h265_poc;
