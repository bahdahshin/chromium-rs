// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the files of `media/filters` and `media/gpu` in the slice
//! `media-filters-s4`:
//!
//! - `media/filters/audio_clock.h` and `.cc`: [`audio_clock`].
//! - `media/filters/file_data_source.h` and `.cc`: [`file_data_source`].
//! - `media/filters/opus_audio_decoder.h` and `.cc`: [`opus_audio_decoder`].
//! - `media/filters/passthrough_dts_audio_decoder.h` and `.cc`:
//!   [`passthrough_dts_audio_decoder`].
//! - `media/filters/pipeline_controller.h` and `.cc`: [`pipeline_controller`].
//! - `media/filters/symphonia_demuxer_stream.h` and `.cc`:
//!   [`symphonia_demuxer_stream`].
//! - `media/gpu/vp8_picture.h` and `.cc`: [`vp8_picture`].
//! - `media/gpu/vp8_reference_frame_vector.h` and `.cc`:
//!   [`vp8_reference_frame_vector`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - Logging is not ported. The `DLOG`, `DVLOG` and `LOG` messages of the
//!   C++ are not written.
//! - Metrics: the UMA histogram `Media.Audio.Decode.OpusCodecDelayMismatch`
//!   is not recorded.
//! - Thread and sequence checks (`DCHECK_CALLED_ON_VALID_SEQUENCE`,
//!   `ThreadChecker`, `SequenceChecker`) are not ported. The Rust types are
//!   not `Send` and are used on one thread.
//! - libopus is not in the crate. The decoder calls it through the
//!   [`opus_audio_decoder::OpusLibrary`] and
//!   [`opus_audio_decoder::OpusMultistream`] traits, which the caller
//!   implements. `OPUS_OK` is the libopus value 0. The libopus headers are not
//!   in the source tree, so that value is not compared with a header.
//! - `VP8Picture::AsV4L2VP8Picture` and `VP8Picture::AsVaapiVP8Picture` always
//!   return `None`: the V4L2 and VA-API backends are not in this crate, so
//!   their return types are [`std::convert::Infallible`] options.
//! - The sequence checker of `Vp8ReferenceFrameVector` is not ported.
//!
//! ## Tests not ported
//!
//! All the tests of the C++ unit test files are ported:
//! `audio_clock_unittest.cc` (9 tests), `file_data_source_unittest.cc` (1
//! test), `pipeline_controller_unittest.cc` (24 tests) and
//! `symphonia_demuxer_stream_unittest.cc` (23 tests). The slice has no unit
//! test file for `opus_audio_decoder`, `passthrough_dts_audio_decoder`,
//! `vp8_picture` or `vp8_reference_frame_vector`. Their tests in this crate
//! are the porter's own.
//!
//! The `file_data_source` test reads `media/test/data/ten_byte_file`, which is
//! not in the source tree. The port writes the same ten bytes, `0123456789`,
//! to a temporary file.
//!
//! ## Differences from the C++
//!
//! - `FileDataSource` reads the whole file into memory. The C++ maps the file
//!   with `base::MemoryMappedFile`. Only the reads and the sizes are visible
//!   to callers. An empty file is invalid, as in the C++ mapping, and reads
//!   fail for it.
//! - `SymphoniaDemuxerStream` runs its read callbacks synchronously. The C++
//!   posts them to the sequence of the caller, and this class has no task
//!   runner of its own.
//! - `PassthroughDTSAudioDecoder` and `OpusAudioDecoder` post their callbacks
//!   to a [`chromium_base::task::TaskQueue`] as the C++ does. `OpusAudioDecoder`
//!   takes the task queue inside [`opus_audio_decoder::ExecutionMode`], so
//!   synchronous mode needs none. The C++ takes a task runner and a mode and
//!   CHECKs them. The C++ `BindCallbackIfNeeded` is three functions here.
//! - `OpusAudioDecoder` decodes into a `Vec<f32>` and copies it into the
//!   [`media_base_s3::audio_buffer::AudioBuffer`]. Before `Initialize` the
//!   discard helper is `None`. A decode of an empty buffer then fails.
//! - `OpusAudioDecoder` uses the `assert!` of the C++ CHECK that the config is
//!   not encrypted, and of the CHECK on the decoded frame count.
//! - `Vp8ReferenceFrameVector` defines `Vp8RefType` and
//!   `NUM_VP8_REFERENCE_BUFFERS` itself, because the `vp8-parser` crate does
//!   not export them.
//! - `SymphoniaDemuxerStream::video_decoder_config` is `NOTREACHED` in the C++
//!   and is `unreachable!` here.
//! - `PipelineController` keeps its state in `Rc<RefCell<..>>`. It runs its
//!   user callbacks after it has released the borrow, so a callback may call
//!   back into the controller. The calls to the pipeline and to the demuxer
//!   are made while the state is borrowed, so the pipeline and the demuxer
//!   must not call back into the controller during such a call. The CDM
//!   callback of `set_cdm` is passed to the pipeline inside that borrow too.
//!   The demuxer is an `Rc<RefCell<D>>`.

pub mod audio_clock;
pub mod file_data_source;
pub mod opus_audio_decoder;
pub mod passthrough_dts_audio_decoder;
pub mod pipeline_controller;
pub mod symphonia_demuxer_stream;
pub mod vp8_picture;
pub mod vp8_reference_frame_vector;
