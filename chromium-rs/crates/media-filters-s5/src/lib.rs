// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the media filters slice `media-filters-s5`.
//!
//! C++ files covered:
//!
//! - `media/filters/decrypting_audio_decoder.{h,cc}`, in
//!   [`decrypting_audio_decoder`].
//! - `media/filters/decrypting_video_decoder.{h,cc}`, in
//!   [`decrypting_video_decoder`].
//! - `media/filters/iamf_audio_decoder.{h,cc}`, in [`iamf_audio_decoder`].
//! - `media/formats/webm/webm_audio_client.{h,cc}`, in [`webm_audio_client`].
//! - `media/formats/webm/webm_projection_parser.{h,cc}`, in
//!   [`webm_projection_parser`].
//!
//! Every function of these files is in `PORTED.tsv`. The C++ unit tests of
//! `decrypting_audio_decoder_unittest.cc`, `decrypting_video_decoder_unittest.cc`,
//! `iamf_audio_decoder_unittest.cc` and `webm_projection_parser_unittest.cc` are
//! ported in the `tests` modules of their files.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - Tracing. The `GetTracingTrack` functions and the `TRACE_EVENT` calls of the
//!   decrypting decoders are left out. The state checks in the code that they
//!   wrap are kept.
//! - `DVLOG`, `DLOG` and other debug-only log lines. Only the `MEDIA_LOG`
//!   messages, which reach the media log, are ported.
//! - The IAMF library (`third_party/iamf_tools`). It has no binding in this tree.
//!   [`iamf_audio_decoder::IamfDecoderFactory`] and
//!   [`iamf_audio_decoder::IamfDecoderInterface`] are the calls that the decoder
//!   makes to it, and the caller supplies an implementation. The numeric values
//!   of the library enums were not compared with the library, because its
//!   headers are not in the tree.
//! - The UMA histograms of the IAMF decoder. The decoder sends each sample to an
//!   [`iamf_audio_decoder::IamfMetricsSink`] supplied by the caller.
//! - The sequence checker (`DCHECK_CALLED_ON_VALID_SEQUENCE`) of the IAMF decoder.
//!   Its state is not shared between threads, as with the decrypting decoders.
//! - The list-level parsing of the WebM video client (`WebMVideoClient`), which
//!   calls the projection parser. That class is not in this slice.
//!
//! ## Tests not ported
//!
//! None. Two groups of tests differ from the C++:
//!
//! - The tests of `webm_projection_parser_unittest.cc` that run the list
//!   parser through `WebMVideoClient` call [`webm_projection_parser::WebMProjectionParser::on_list_end`]
//!   directly with the same inputs, and check the same results.
//! - The IAMF tests use a fake [`iamf_audio_decoder::IamfDecoderFactory`] that
//!   reports the requested output layout as the selected mix. They test the
//!   decoder logic, not the output of the IAMF library.
//!
//! ## Differences from the C++
//!
//! - The decrypting decoders are not `AudioDecoder` or `VideoDecoder` trait
//!   objects. Those traits take a `CdmContext` marker with no methods, so the
//!   decoder could not register for CDM events through them. Both decrypting
//!   decoders implement [`media_base_s5::decoder::Decoder`] and have inherent
//!   `initialize`, `decode` and `reset` methods, which take the CDM context and the
//!   decryptor. The IAMF decoder implements `AudioDecoder`, because it does not
//!   need a CDM.
//! - The decryptor is shared as `Rc<RefCell<dyn Decryptor>>`, and the CDM as
//!   `Rc<RefCell<dyn CdmContext>>`. The decrypting decoders hold a `Weak` to their
//!   state in the callbacks that the decryptor keeps.
//! - Callbacks that C++ posts with `BindPostTaskToCurrentDefault` are posted to
//!   the [`chromium_base::task::TaskQueue`]. The waiting callback is called
//!   directly, as in C++. The IAMF decoder runs its callbacks inline in
//!   synchronous mode.
//! - The decrypting decoders set the color space and the HDR metadata of each
//!   output frame. A frame that is shared cannot be changed, so the decode fails
//!   with `Failed`, and the decoder enters the decode-finished state. C++ always
//!   changes the frame.
//! - The `CHECK` calls of the IAMF decoder are `assert!`s with a `# Panics` note.
//!   A partial frame from the IAMF library is a `Failed` result, not a crash.
//! - `AudioBuffer::create_buffer` always returns a buffer, so the null check
//!   after `CreateBuffer` in C++ has no counterpart. A frame count that is not
//!   positive panics in the buffer constructor. The frame size is checked before
//!   any buffer is created.
//! - `WebMProjectionParser` duplicates the projection logic of the `webm-parser`
//!   crate. The `webm-parser` version has its own value types and no media log.
//!   This crate defines the parser with the `media-base-s2` types, so that the
//!   `MEDIA_LOG` messages are kept and the names are in this crate.
//! - `WebMAudioClient` and `WebMProjectionParser` implement
//!   [`webm_parser::parser::WebMParserClient`]. The C++ classes have the same
//!   methods, named `OnUInt`, `OnFloat`, `OnBinary` and `OnListEnd`.
//! - `GetTracingTrack` and the sequence checks are left out, as described above.

pub mod decrypting_audio_decoder;
pub mod decrypting_video_decoder;
pub mod iamf_audio_decoder;
pub mod webm_audio_client;
pub mod webm_projection_parser;
