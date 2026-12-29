// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these files of Chromium's media filters and WebM formats:
//!
//! - `media/filters/wsola_internals.{h,cc}` in [`wsola_internals`]
//! - `media/formats/webm/cluster_builder.{h,cc}` in [`cluster_builder`]
//! - `media/filters/decoder_stream.{h,cc}` in [`decoder_stream`]
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `decoder_stream.cc` trace events: the `TRACE_EVENT` calls are not emitted.
//!   The name helpers are ported: `get_tracing_track` (a `NamedTrack`, which
//!   is a track name and the identity of the stream; it does not use Perfetto),
//!   the `get_*_trace_string` family, and `get_status_string`.
//! - `wsola_internals.cc` selects a SIMD routine at run time. The Rust port
//!   picks the same lane layout and reduction order for AVX2 with FMA, SSE,
//!   and NEON, and the sequential C order elsewhere. It uses no intrinsics.
//!
//! ## Tests not ported
//!
//! - `media/filters/wsola_internals.cc` and `media/formats/webm/cluster_builder.cc`
//!   have no C++ unit test file in the source tree.
//! - `media/filters/video_decoder_stream_unittest.cc`: 62 of its 63 `TEST_P`
//!   cases are ported in `decoder_stream/tests.rs`, each for all 13 parameter
//!   sets of its instantiations (Clear, EncryptedWithDecryptor,
//!   EncryptedWithoutDecryptor, Clear_Parallel). `Read_ProperMetadata` is not
//!   ported: its decode and processing times are set by `decoder_stream_traits`
//!   of `gpu-command-buffer-s8`, which reads a real monotonic clock through a
//!   private function, so `FastForwardBy` on the test queue does not move them.
//!   The `EXPECT_MEDIA_LOG` checks of `Read_DemuxerStreamReadError` are not made:
//!   that port checks the read status only.
//! - `media/filters/audio_decoder_stream_unittest.cc`: both `TEST`s are ported,
//!   `FlushOnConfigChange` and `ExtremeTimestampDeltasDoNotCrash`, with the fake
//!   audio decoder and the scripted audio demuxer in `decoder_stream/tests.rs`.
//!
//! ## Differences from the C++
//!
//! - `decoder_stream`: `DecoderBuffer` is not `Clone`, and the decoders take
//!   `Arc` while the demuxers give `Rc`. A buffer that is shared is reported as
//!   `DemuxerStreamStatus::Error`. The state is shared through `Rc<RefCell<_>>`
//!   and the posted callbacks hold `Weak` references, with epoch counters in
//!   place of `WeakPtr` invalidation. The `FeatureList` is passed in rather than
//!   read from a global. Decoder queries are cached while the decoder is
//!   borrowed. `NotifyError` is not called, because `MediaLog` does not expose
//!   the status data here. A video frame that is still shared when its decoder
//!   outputs it is delivered without the traits' metadata and `Drop` decision.
//! - The encrypted parameter sets use a fake `Decryptor` in place of the C++
//!   `MockDecryptor`; no `DecryptingVideoDecoder` is written.
//! - `base::HeapArray` is a `Vec<u8>`. Its unused bytes are zero, not uninitialized.
//! - `ClusterBuilder::finish` returns `Box<Cluster>`, as the C++ returns a
//!   `std::unique_ptr<Cluster>`.
//! - `base::SpanWriter` is replaced by a write position into the builder's buffer.
//! - The WebM unknown-size marker comes from `webm_parser::constants::UNKNOWN_SIZE`.
pub mod cluster_builder;
pub mod decoder_stream;
pub mod wsola_internals;
