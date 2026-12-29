// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of files in `media/base` (slice `media-base-s5`).
//!
//! ## Files ported
//!
//! - `media/base/decrypt_config.h` and `.cc`: `decrypt_config`, with
//!   `DecryptConfig`.
//! - `media/base/media_resource.h` and `.cc`: `media_resource`, with the
//!   `MediaResource` trait.
//! - `media/base/decoder.h` and `.cc`: `decoder`, with `AudioDecoderType`,
//!   `VideoDecoderType`, `active_linux_video_decoder_type` and the `Decoder`
//!   trait.
//! - `media/base/video_decoder_config.h` and `.cc`: `video_decoder_config`, with
//!   `VideoDecoderConfig` and `AlphaMode`.
//! - `media/base/decoder_buffer_side_data.h` and `.cc`:
//!   `decoder_buffer_side_data`, with `DecoderBufferSideData` and
//!   `ConfigVariant`.
//! - `media/base/decoder_buffer.h` and `decoder_buffer.cc`: `decoder_buffer`,
//!   with `DecoderBuffer`.
//! - `media/base/encoder_status.h` and `.cc`: `encoder_status`, with
//!   `EncoderStatusCodes` and `EncoderStatus`.
//! - `media/base/stream_parser.h` and `.cc`: `stream_parser`, with the
//!   `StreamParser` trait, `ParseStatus`, `InitParameters` and
//!   `merge_buffer_queues`.
//! - `media/base/media_track.h`: `media_track`, with `MediaTrack` and
//!   `ForwardingTrackManager`.
//! - `media/base/pipeline_status.h` and `.cc`: `pipeline_status`, with
//!   `PipelineStatusCodes`, `PipelineStatus`, `PipelineInfo` and
//!   `PipelineStatistics`.
//! - `media/base/renderer.h` and `.cc`: `renderer`, with `RendererType` and the
//!   `Renderer` trait.
//! - `media/base/renderer_factory.h` and `.cc`: `renderer_factory`, with the
//!   `RendererFactory` trait.
//! - `media/base/renderer_factory_selector.h` and `.cc`:
//!   `renderer_factory_selector`, with `RendererFactorySelector`.
//! - `media/base/audio_timestamp_helper.h` and `.cc`:
//!   `audio_timestamp_helper`, with `AudioTimestampHelper`.
//! - `media/base/video_bitrate_allocation.h` and `.cc`:
//!   `video_bitrate_allocation`, with `VideoBitrateAllocation`.
//!
//! ## Not ported
//!
//! - `media/base/media_track.cc` is not in this slice, so it is not ported.
//!   Of `media/base/media_track.h`, only the `MediaTrack` and
//!   `ForwardingTrackManager` types are ported. `CreateVideoTrack`,
//!   `CreateAudioTrack`, `VideoKindToString`, `AudioKindToString` and
//!   `TrackTypeToStr` are defined in `media_track.cc`, so they are not here.
//! - `media/base/stream_parser.cc`: `StreamParser::ProcessChunks` logs with
//!   `NOTIMPLEMENTED`. The logging is left out, and the function returns false.
//! - `media/base/decoder_buffer.h`: `DecoderBuffer` is a plain owned value.
//!   `scoped_refptr` is replaced by `Arc` at the callers, and the factories
//!   return the buffer by value.
//! - The `MediaSerializer` and `MediaLog` outputs of the pipeline status and
//!   the renderer are not ported, as `media_log.h` is in a crate that is not
//!   ported yet.
//! - The shared memory mapping of `DecoderBuffer::FromSharedMemoryRegion` is
//!   behind the `MapSharedMemoryRegion` trait, which the caller implements. The
//!   OS mapping calls are not ported.
//! - The `DecoderBuffer::ExternalMemory` interface is a trait, and the caller
//!   implements it.
//!
//! ## Tests not ported
//!
//! - `decoder_buffer_unittest.cc`, `FromSharedMemoryRegion` tests with
//!   `base::UnsafeSharedMemoryRegion` and `base::ReadOnlySharedMemoryRegion`:
//!   they need the shared memory mapping of the C++ base library. The same
//!   behaviour is tested with a fake `MapSharedMemoryRegion`.
//! - `video_decoder_config_unittest.cc`: all tests are ported.
//! - `stream_parser_unittest.cc`: the `StreamParserBuffer` constructors are
//!   replaced by `FakeBuffer` in the tests, and the three ways of making the
//!   buffer are the same here. The merge behaviour is tested fully.
//!
//! ## Differences from the C++
//!
//! - The C++ `CHECK`s that stop the process are `assert!`s here, and the C++
//!   `DCHECK`s are `debug_assert!`s. The `NotFatalUntil` checks of
//!   `DecoderBuffer::set_duration` are `debug_assert!`s, so an invalid duration
//!   is stored in release builds, as it is now.
//! - `VideoDecoderConfig` and `DecoderBufferSideData` are plain values. The
//!   C++ `Clone` and the copy operations are `Clone`.
//! - The `Default` impl of `VideoDecoderConfig` gives the same values as the
//!   C++ default constructor, which sets each member's default initializer.
//!   The config is not valid until `initialize` is called.
//! - Where C++ calls `value()` on an optional that may be empty, the Rust code
//!   returns `Option` and does not stop the process.
//! - `StreamParser::Init` takes the media log as `&mut`, not as a nullable
//!   pointer.
//! - `merge_buffer_queues` treats an empty queue as a non-audio queue. The C++
//!   `DCHECK`s that the queues are not empty.
//! - The C++ `base::circular_deque` and `base::flat_map` are `VecDeque` and
//!   `BTreeMap`. The iteration order of the map is the same, sorted by key.
//! - `VideoDecoderConfig::as_human_readable_string` needs the `gfx` calls as a
//!   trait, `GfxToString`, as the color space and HDR metadata strings are in
//!   code that is not ported in a crate.

pub mod audio_timestamp_helper;
pub mod decoder;
pub mod decoder_buffer;
pub mod decoder_buffer_side_data;
pub mod decrypt_config;
pub mod encoder_status;
pub mod media_resource;
pub mod media_track;
pub mod pipeline_status;
pub mod renderer;
pub mod renderer_factory;
pub mod renderer_factory_selector;
pub mod stream_parser;
pub mod video_bitrate_allocation;
pub mod video_decoder_config;
