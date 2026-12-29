// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/memory_data_source.{h,cc}` and
//! `media/filters/video_renderer_algorithm.{h,cc}`, and of
//! `media/formats/webm/webm_stream_parser.{h,cc}`. The `base/moving_window.h`
//! helper and the `WallClockTimeSource` of `media/filters/` are ported as
//! supporting modules.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! Nothing in the listed files is left out.
//!
//! ## Tests not ported
//!
//! - `media/formats/webm/webm_stream_parser_unittest.cc`, `WebMStreamParserTest`,
//!   7 tests. `VerifyMediaTrackMetadata`, `VerifyDetectedTrack_AudioOnly`,
//!   `VerifyDetectedTrack_VideoOnly` and `VerifyDetectedTracks_AVText` read
//!   `bear.webm`, `bear-320x240-audio-only.webm`, `bear-320x240-video-only.webm`
//!   and `bear-vp8-webvtt.webm` from `media/test/data`, which is not in the
//!   source tree. `ColourElement`, `ColourElementWithUnspecifiedRange` and
//!   `ParseVideoWithSphericalMetadata` read `colour.webm`,
//!   `colour_unspecified_range.webm` and `bear-spherical-metadata.webm` from the
//!   same folder, and their colour and spherical values come from the C++ video
//!   client, which is in no slice. The parser's own tests with synthetic bytes
//!   are in `webm_stream_parser_tests.rs`.
//! - `media/filters/wall_clock_time_source_unittest.cc` is not in this slice's
//!   file list. `wall_clock_time_source.rs` has two tests of its own.
//! - `VideoRendererAlgorithmCadenceTest` is a `TEST_P` over display and frame
//!   rates. It becomes one `#[test]` that loops over the same rate pairs, so
//!   each pair is not reported as a separate case.
//!
//! ## Differences from the C++
//!
//! - `WebMStreamParser<C>` takes its audio, video and content-encodings clients,
//!   and its buffer type, through [`webm_stream_parser::WebMStreamClients`].
//!   The C++ class creates them itself. The video client (`webm_video_client.cc`)
//!   is in no slice, the audio client of `media-filters-s5` does not implement
//!   the `media-formats-s2` client trait, and no crate implements the
//!   content-encodings client trait, so the caller supplies the clients.
//!   `WebMClusterParser` (`media-formats-s4`) and `WebMTracksParser`
//!   (`media-formats-s2`) are used directly.
//! - The byte queue is taken out of the parser while `parse` runs, and put back
//!   on every path. The C++ `CHECK`s are `assert!`s.
//! - The `MEDIA_LOG` messages of the parser are kept. The `DVLOG` calls are not
//!   ported.
//! - `WebMStreamParser::Init` takes the media log as `&mut MediaLog`, and clones
//!   it. `MediaTracks` is `media_base_s8::media_tracks::MediaTracks`.
//! - The creation date of the Info element is converted from `SystemTime` to
//!   `base::Time`, with a null time when no date was parsed.
//! - `VideoRendererAlgorithm::EnqueueFrame` takes the frame by value, and
//!   `Render` returns `Rc<VideoFrame>`, since frames are shared with `Rc` here.
//!   `frames_dropped` is an `Option<&mut usize>`.
//! - `AccountForMissedIntervals` does not take `deadline_max`, because the C++
//!   does not use it.
//! - `DVLOG` debug logs are not ported. `LIMITED_MEDIA_LOG` warnings are kept.
//! - `ticks_difference` computes `TimeTicks - TimeTicks` as raw microseconds,
//!   as the C++ does. `chromium_base` subtracts through `TimeDelta`, which keeps
//!   infinite values infinite, so `MAX - MAX` would not be zero there.
//! - `VideoFramePool` (`media/base/video_frame_pool`) is in no crate and is not
//!   used. The tests create frames with `VideoFrame::create_frame`. The pool
//!   only reuses buffers, so the algorithm results do not depend on it.
//! - `base::RandBytes` in the memory data source tests is replaced by a
//!   deterministic byte pattern, so results do not vary between runs.
//! - The tests use a `ZeroTickClock` wrapper around `chromium_base`'s
//!   `TestClock`, which starts one day in. The wrapper starts at zero, as the
//!   C++ `SimpleTestTickClock` does, so the deadlines computed from zero match.
//! - `WallClockTimeSource` has its `TimeSource` base class inlined. The
//!   `COARSE_WALL_CLOCK_TIME_SOURCE` feature is read once at construction, and
//!   a `RefCell` replaces the lock.
//! - `moving_window` is a port of `base::MovingAverageDeviation`, which no
//!   crate has.
//! - Accessors used only by the tests (`effective_frames_queued`,
//!   `set_time_stopped`, `frames_queued`, `average_frame_duration`,
//!   `last_frame_end_time`, `last_frame`, `render_interval`,
//!   `disable_frame_dropping`) are public methods, not C++ inline getters.

pub mod memory_data_source;
pub mod moving_window;
pub mod time_util;
pub mod video_renderer_algorithm;
pub mod wall_clock_time_source;
pub mod webm_stream_parser;
