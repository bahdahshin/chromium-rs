// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the slice `media-formats-s1`: `media/formats/mp4/hevc.{h,cc}`,
//! `media/formats/mp4/stream_parser_metadata_track.{h,cc}`, and the D3D video
//! decoder files `media/gpu/windows/d3d_status.h`,
//! `media/gpu/windows/d3d_video_decoder_wrapper.{h,cc}` and
//! `media/gpu/windows/d3d_video_decoder_client.h`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `hevc.cc`: the parsing of the parameter sets, SEI messages and HDR
//!   metadata in `HEVCDecoderConfigurationRecord::ParseInternal`, and the
//!   accessors `GetColorSpace`, `GetChromaSampling`, `GetHDRMetadata` and
//!   `GetAlphaMode`. The C++ compiles them only with
//!   `ENABLE_HEVC_PARSER_AND_HW_DECODER`. The workspace sets that flag to
//!   false (`media-base-s8`, `supported_types.rs`), and this port follows that
//!   build. The parsing also needs a Skia HDR AGTM parser: the trait
//!   `SkHdrAgtmParser` is in `ui-gfx-s5`, and no crate implements it for Skia.
//!   The header `hevc.h` declares the same four accessors, and the private
//!   fields that hold their values, under the same flag. They are not declared
//!   here.
//! - `box_definitions.h`: the `Box` base class is not in any crate. The
//!   record is the one that `media-formats-mp4-3` defines, and its box methods
//!   are the trait `HevcDecoderConfigurationRecordExt` here.
//! - `stream_parser_metadata_track.cc`: `AttachMetadataOrHoldBuffers` is
//!   ported as `StreamParserMetadataTrack::attach_metadata_or_hold_buffers`.
//!   Its queues hold `Arc` buffers, and the C++ attaches metadata by setting
//!   the side data of a buffer through a mutable reference. So the attach step
//!   takes the trait `SharedBufferMetadataTrack`, whose buffers set their side
//!   data through `&self`. No buffer type in the crates does that yet:
//!   `media-base-s5` and `media-base-s6` set side data only through `&mut`.
//!   Until one does, the function runs only on the test buffers.
//! - `media/base/metadata_track.{h,cc}`: the `MetadataTrack` class is in no
//!   crate and its `.cc` is in no slice. It is taken as the trait
//!   `MetadataTrack`. Its `SetSerializedAgtm` needs the Skia AGTM parser,
//!   `SkHdrAgtmParser`, which no crate implements for Skia.
//! - `d3d_status.h`: `logging::SystemErrorCodeToString` is not in the public
//!   API of any crate. `media-base-s6` has a POSIX version that is private to
//!   that crate. The caller gives the message in
//!   `HResultData::system_message`.
//!
//! ## Tests not ported
//!
//! - `hevc_unittest.cc`: all five tests are in `hevc::tests`. The helper
//!   `HevcStringToAnnexB` is compiled only with `ENABLE_PLATFORM_HEVC`, so the
//!   tests have their own copy of it for the NAL unit types that they use.
//!   `HEVCDecoderConfigurationRecordDefaultValues` does not check the color
//!   space, chroma sampling, HDR metadata and alpha mode, which are compiled only
//!   with `ENABLE_HEVC_PARSER_AND_HW_DECODER`.
//! - `stream_parser_metadata_track_unittest.cc`: `AttachMetadata`,
//!   `HoldBuffers`, `AllSamplesReceived` and `OrderVerification` are ported in
//!   `stream_parser_metadata_track::tests`, with the same buffers, timestamps,
//!   durations and checks of order, hold and flush. Two parts are not checked:
//!   - The `fHdrReferenceWhite` values (400, 200 and 1337). The C++
//!     `MetadataTrack` parses the payload with the Skia AGTM parser, which no
//!     crate implements. The tests attach the payload bytes as a stand-in, and
//!     check that the attached value is the payload of the metadata buffer
//!     that covers the render buffer. This does not test the AGTM parse.
//!   - The real `MetadataTrack`, whose `.cc` is in no slice. The tests use a
//!     fake with the interval semantics of `IntervalMap`, and a test buffer
//!     whose side data is set through `&self`.
//!
//! ## Differences from the C++
//!
//! - `HEVC::InsertParamSetsAnnexB` and `HEVC::AnalyzeAnnexB` take a
//!   `FeatureList`, because the H.265 NAL unit parser reads its feature from one.
//! - `HEVC::InsertParamSetsAnnexB` returns false for an empty buffer, and reads
//!   nothing.
//! - `HEVCDecoderConfigurationRecord::ParseInternal`: the C++ resizes each NAL
//!   unit list to the count that was read, before it reads the units. Here each
//!   NAL unit is added when it is read, so a count in damaged data cannot
//!   allocate more units than the data holds. The array list has
//!   `num_of_arrays` entries, at most 255, as in the C++. After a failed parse,
//!   a NAL unit list holds only the units that were read, while the C++ list
//!   also has empty entries for the rest.
//! - `d3d_video_decoder_wrapper.cc`: the template
//!   `AppendBitstreamAndSliceDataWithStartCode` has no template parameter. Its
//!   three instantiations use the same structure, so the method takes
//!   [`d3d_video_decoder_wrapper::DxvaSliceShort`].
//! - `HevcBitstreamConverter::analyze` is an inherent method. The C++ protected
//!   `Analyze` override is not part of the `BitstreamConverter` trait.
//! - `D3DStatusTraits::OnCreateFrom` takes the system message from its caller
//!   and checks it for UTF-8, in place of the C++ `SystemErrorCodeToString`.
//! - `D3DVideoDecoderWrapper` is a trait with a state struct. The C++ abstract
//!   class has the data members, and its non-virtual methods use them.
//! - `StreamParserMetadataTrack::AttachMetadataOrHoldBuffers` attaches with
//!   `SharedBufferMetadataTrack::try_attach_metadata_shared`, which takes a
//!   shared buffer, in place of the C++ `TryAttachMetadata(DecoderBuffer&)`.
//!   The trait `MetadataTrack` keeps its `&mut` method unchanged.
//! - `D3DVideoDecoderClient::GetPicture` returns an `Arc` of the picture
//!   buffer, in place of a raw pointer.
//!
//!
//!
pub mod d3d_status;
pub mod d3d_video_decoder_client;
pub mod d3d_video_decoder_wrapper;
pub mod hevc;
pub mod stream_parser_metadata_track;
