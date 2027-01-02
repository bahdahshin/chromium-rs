// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `media/mojo` and
//! `media/cast/openscreen` that this slice covers:
//!
//! - `media/mojo/mojom/speech_recognition_result.h` and `.cc`
//!   (module `speech_recognition_result`)
//! - `media/mojo/services/mojo_media_log.h` and `.cc`
//!   (module `mojo_media_log`)
//! - `media/mojo/common/media_type_converters.h` and `.cc`
//!   (module `media_type_converters`): the `mojo::TypeConverter`
//!   specializations for `DecryptConfig`, `DecoderBufferSideData`,
//!   `DecoderBuffer` and `AudioBuffer`, as `*_to_mojom` and `*_from_mojom`
//!   functions.
//! - `media/mojo/common/validation_utils.h` and `.cc` (module
//!   `validation_utils`)
//! - `media/mojo/mojom/video_encoder_info_mojom_traits.h` and `.cc`
//!   (module `video_encoder_info_mojom_traits`)
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `media/cast/openscreen/remoting_proto_enum_utils.h` and `.cc`: the
//!   conversions need the `openscreen::cast` protobuf types of
//!   `third_party/openscreen/src/cast/streaming/remoting.pb.h`. That header is
//!   generated from a `remoting.proto` of openscreen, and neither file is in the
//!   source tree, nor does any crate have the types. The functions are listed as
//!   missing in `PORTED.tsv`.
//! - The wire serialization step of `ConvertAudioBuffer_EOS` in
//!   `media/mojo/common/media_type_converters_unittest.cc`: it calls
//!   `mojom::AudioBuffer::Serialize` and `Deserialize`, which the mojom
//!   compiler generates. No such encoder is in this tree, so the test checks
//!   the conversion round trip only.
//!
//! ## Tests not ported
//!
//! - Every other `TEST` of `media/mojo/common/media_type_converters_unittest.cc`
//!   is ported as a `#[test]` in `media_type_converters_tests.rs`, with the
//!   same inputs and expected values, except the serialization step above.
//!
//! ## Differences from the C++
//!
//! - `MojoMediaLog` does not hold a `mojo::Remote`. A `Remote` is not `Send`,
//!   and a `MediaLogBackend` must be. The caller supplies a `Send` sink that
//!   forwards each record to the remote. The sink runs on the thread that made
//!   the log, where the C++ would use its task runner, and records from other
//!   threads are posted there with a `RemotePoster`.
//! - `TimingInformation` equality ignores `originating_media_timestamps`, as
//!   the C++ `operator==` does.
//! - `MojomTypeTraits` stands for the C++ `StructTraits` of
//!   `AudioDecoderConfig`, `VideoDecoderConfig` and `HDRMetadata`, which are
//!   in no crate of this tree. The caller supplies them, so
//!   `decoder_buffer_to_mojom` and `decoder_buffer_from_mojom` take them as
//!   a parameter.
//! - Where the C++ `DCHECK`s or `CHECK`s on input from the other process, the
//!   port returns `None` instead. That covers a `DecryptConfig` whose key ID
//!   is empty or whose IV is not 16 bytes, an EOS buffer whose next config is
//!   not valid (C++ `DecoderBuffer::CreateEOSBuffer` has a `CHECK`), and a
//!   size that does not fit in `u32`.
//! - An audio buffer with an invalid frame count, sample format, or size
//!   mismatch becomes an end-of-stream buffer, as in the C++
//!   `TypeConverter<scoped_refptr<AudioBuffer>>::Convert`.
//! - An audio buffer whose channel count is zero also becomes an end-of-stream
//!   buffer, including a bitstream buffer with data. The C++ keeps such a
//!   bitstream buffer with no channels. The port does not create one, because
//!   the audio code of this tree assumes at least one channel
//!   (`AudioBuffer::wrap_or_copy_to_audio_bus` asserts it), and untrusted input
//!   must not reach that assertion.
//! - The channel layout conversions are copied from
//!   `services-network-s18/src/audio_parameters_mojom_traits.rs`, because that
//!   crate is too large to depend on here.
//! - `FakeTraits` in the tests refuses values it does not know, so it
//!   cannot round trip an aspect ratio other than the one of the config's
//!   natural size: `VideoAspectRatio` has no accessor for its kind and value.

pub mod media_type_converters;
pub mod mojo_media_log;
pub mod speech_recognition_result;
pub mod validation_utils;
pub mod video_encoder_info_mojom_traits;
