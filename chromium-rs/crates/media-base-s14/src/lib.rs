// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of `media/base`, `media/capture/video/chromeos`,
//! `media/gpu/chromeos`, `media/remoting` and `media/webrtc/voice_isolation`
//! that make up this slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `media/base/`: `audio_hash`, `audio_renderer_sink`,
//!   `async_destroy_video_encoder`, `audio_capturer_source`, `audio_pull_fifo`,
//!   `cdm_session_tracker`, `decoder_factory`, `frame_rate_estimator`,
//!   `interval_map`, `key_system_capability`, `media_content_type`,
//!   `memory_dump_provider_proxy`, `reentrancy_checker`, `seekable_buffer`,
//!   `simple_watch_timer`, `use_after_free_checker`,
//!   `wait_and_replace_sync_token_client`. Each C++ `.h` and `.cc` pair is one
//!   module with the same name.
//! - `media/capture/video/chromeos/`: `capture_metadata_dispatcher`,
//!   `pixel_format_utils`.
//! - `media/gpu/chromeos/`: `gpu_buffer_layout`.
//! - `media/remoting/`: `receiver_controller`, `remoting_triggers`
//!   (from `triggers.h`).
//! - `media/webrtc/voice_isolation/`: `voice_isolation_component`.
//!
//! ## Not ported
//!
//! - Logging: `VLOGF` in `gpu_buffer_layout`, and the `LOG(ERROR)` lines that
//!   the interval map test prints on failure. Assertions keep the checks.
//! - `base::MovingMinMax` of `base/moving_window.h` is in no crate.
//!   `frame_rate_estimator` has a private type with the behaviour that the
//!   estimator needs: the minimum and maximum of the last samples, and their
//!   count, which stops at the window size.
//! - `AudioProcessingMetadata::FromAudioInputBufferParameters` and
//!   `WriteToAudioInputBufferParameters` are not ported: their struct
//!   `AudioInputBufferParameters` is not in any crate. The struct itself, with
//!   its `voice_isolation_effort`, and `AudioProcessorControls` are ported in
//!   `audio_capturer_source`.
//! - `GpuVideoAcceleratorFactories` is an empty trait: its C++ class is not in
//!   any crate.
//! - The `SequencedTaskRunner` parameters of `DecoderFactory` are left out: no
//!   crate has that type, and the default bodies do not use it.
//! - The crash key of `UseAfterFreeChecker` is not set. Its name is used in
//!   the panic message.
//! - `MemoryDumpProviderProxy` registers itself through the trait
//!   `MemoryDumpRegistry`, with an id and a name. The trace types of
//!   `base::trace_event` are type parameters, and the sequenced task runner of
//!   the registration is left out.
//! - `SimpleWatchTimer` uses the trait `RepeatingTimer`. The owner calls
//!   `tick` each time the timer fires.
//! - `ReceiverController` uses the traits `MainTaskRunner` (for the
//!   `RunsTasksInCurrentSequence` checks and the posted calls) and
//!   `RpcMessenger` (for the `openscreen` messenger). `get_instance` is a
//!   thread-local singleton that takes the constructor as a parameter.
//! - `wait_and_replace_sync_token_client` uses `InterfaceBase` of
//!   `gpu-command-buffer-s1`. Its methods take the signed bytes of the sync
//!   token, as the C++ `int8_t*` does.
//!
//! ## Tests not ported
//!
//! - `reentrancy_checker_unittest.cc`, `ReentrantUse`: the death check is
//!   ported with `catch_unwind` and checks the message. The last call of the
//!   C++ test, `UseNonReentrantScope()`, runs while the test's own scope still
//!   holds the checker. With the check on, it stops the test process, so it is
//!   not ported.
//! - `audio_pull_fifo_unittest.cc` is one test with eleven parameters. It is
//!   ported as one test that runs the eleven values in turn.
//! - `frame_rate_estimator_unittest.cc` has five tests, each with fifteen
//!   parameter pairs. Each is ported as one test that runs the pairs in turn.
//!
//! ## Differences from the C++
//!
//! - `SeekableBuffer` keeps its totals in `usize` with saturating arithmetic.
//!   The C++ `CheckedNumeric` stops the process on overflow. A total of
//!   `usize::MAX` bytes cannot be held in memory, so this does not change what
//!   a caller can observe. `append` and `append_buffer` take the data as a
//!   slice and as an `Rc<DataBuffer>`.
//! - The `SeekableBuffer` and `AudioHash` tests make their random data with a
//!   deterministic generator. They do not use `rand()`, so the values differ
//!   from the C++ test. The checks compare against the generated data.
//! - The `FakeAudioRenderCallback` of the audio hash test is written in the test
//!   module. It has no fade-in, which the test does not use.
//! - `media::TestRandom` (`test_random.h`) is written in the test module of
//!   `interval_map`, as a Park-Miller generator with the same seed handling.
//! - `AudioHash::update` reads no frame past the end of a channel.
//!   `AudioHash::is_equivalent` reads the text with the rules of the C++
//!   stream extraction. After a read fails, the stream stays failed: the
//!   values that follow keep the last value that was set.
//! - `FrameRateEstimator` converts a bucket with `as i32`, which saturates.
//! - `ReentrancyChecker` always checks. The C++ macros check only when DCHECKs
//!   are on.
//! - `AudioPullFifo::new` stops the process if `frames` is negative, as the
//!   C++ `checked_cast` does.
//! - `interval_map`: a key below the smallest key stops the process, as the
//!   C++ CHECK does.
//! - `receiver_controller`: the posted calls take `Rc` references to the
//!   controller. The sink that the controller gives the remotee holds a `Weak`
//!   reference, so the controller and the pipe do not keep each other alive.
//! - The enumerations of `remoting_triggers` and `voice_isolation_component`
//!   keep the C++ values. Their variants are in Rust case, for example
//!   `UnknownStartTrigger`.
//! - `DRM_FORMAT_NV12` and `DRM_FORMAT_R8` are computed with the `fourcc_code`
//!   macro of the kernel's `drm_fourcc.h`. They were compared with the system
//!   header `/usr/include/drm/drm_fourcc.h`, not with a copy in the source tree.

pub mod async_destroy_video_encoder;
pub mod audio_capturer_source;
pub mod audio_hash;
pub mod audio_pull_fifo;
pub mod audio_renderer_sink;
pub mod capture_metadata_dispatcher;
pub mod cdm_session_tracker;
pub mod decoder_factory;
pub mod frame_rate_estimator;
pub mod gpu_buffer_layout;
pub mod interval_map;
pub mod key_system_capability;
pub mod media_content_type;
pub mod memory_dump_provider_proxy;
pub mod pixel_format_utils;
pub mod receiver_controller;
pub mod reentrancy_checker;
pub mod remoting_triggers;
pub mod seekable_buffer;
pub mod simple_watch_timer;
pub mod use_after_free_checker;
pub mod voice_isolation_component;
pub mod wait_and_replace_sync_token_client;
