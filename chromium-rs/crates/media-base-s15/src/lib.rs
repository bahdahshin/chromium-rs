// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `media/base`, and of the related files
//! `media/video`, `media/cdm`, `media/cast/common`, and
//! `media/webrtc/voice_isolation` that the slice lists.
//!
//! Files covered:
//!
//! - `media/base`: `audio_block_fifo`, `audio_bus_pool`, `audio_fifo`,
//!   `audio_processing_metadata`, `audio_push_fifo`, `audio_renderer`,
//!   `callback_timeout_helpers`, `cdm_initialized_promise`,
//!   `feedback_signal_accumulator`, `null_video_sink`, `offloading_audio_encoder`,
//!   `tuneable`, `video_renderer_sink`.
//! - `media/video`: `offloading_video_encoder`, `gpu_video_accelerator_factories`.
//! - `media/cdm`: `output_protection`.
//! - `media/cast/common`: `mod_util`.
//! - `media/webrtc/voice_isolation`: `stft_voice_isolation`.
//! - `media/base` helpers used here: `sample_types` wraps the sample traits of
//!   `media-base-s12` for `media-base-s1`, and `time_source` holds the
//!   `TimeSource` interface of `time_source.h`.
//!
//! ## State
//!
//! This crate has not been accepted, because no reviewer has compared all of
//! its files with the C++ yet.
//!
//! ## Not ported
//!
//! - The constructors of `OffloadingAudioEncoder` and `OffloadingVideoEncoder`
//!   that ask the thread pool for a work runner. `chromium-base` has no thread
//!   pool. The wrapped encoders and their callbacks are `Rc`-based and not
//!   `Send`, so they cannot run on a thread of their own. The caller gives the
//!   work runner, which runs on the caller's thread. These two functions are
//!   marked `missing` in `PORTED.tsv`.
//! - The `base::Unretained` and sequence checks (`DCHECK_CALLED_ON_VALID_SEQUENCE`,
//!   `SEQUENCE_CHECKER`) of the offloading encoders and `CallbackWithTimeoutHelper`.
//!   Rust code runs on one thread here, and the callers keep to it.
//! - Tracing (`TRACE_EVENT0`) in `offloading_video_encoder`.
//! - `media/base/audio_renderer.cc` has no code beyond its header.
//!
//! ## Tests not ported
//!
//! - The wall-clock assertion of the clockless test in `null_video_sink`: the
//!   test runs on mock time here, so it cannot check the real clock.
//! - The test of `audio_block_fifo` that relies on the C++ allocator cache to
//!   check that blocks are zero-initialized. Rust allocates the blocks
//!   directly, so that test only checks the zeroing of the blocks it makes.
//! - `offloading_audio_encoder_unittest.cc` and `offloading_video_encoder_unittest.cc`
//!   create their work runner with `base::ThreadPool`. The ported tests of the
//!   same names give the encoder a mock work runner, a `TaskQueue`, instead.
//!
//! ## Differences from the C++
//!
//! - `stft_voice_isolation`: pffft is not in the tree. The FFT is the trait
//!   `RealFft`, which the caller supplies through a `RealFftFactory`. It uses
//!   the ordered layout of pffft (FFTPACK order, with the Nyquist bin last),
//!   and its backward transform is unscaled, as in pffft. The workspace buffer
//!   of pffft is not kept. The C++ `AlignedHeapArray` buffers are `Vec`s. The
//!   eight C++ tests are ported. They use a naive DFT in `f64` as the FFT.
//! - `gpu_video_accelerator_factories`: `GpuVideoAcceleratorFactories` is a
//!   trait. Its `VideoEncodeAccelerator` is an associated type, and the
//!   methods that return a C++ pointer or `unique_ptr` which may be null
//!   return `Option`. `RasterContextProvider` has no methods, as the factories
//!   only pass it on. The channel token is `Option<UnguessableToken>`, because
//!   the Rust `UnguessableToken` is never empty, and `None` is the empty token
//!   of the C++ code. The deprecated `OutputFormat` values are not ported, as
//!   in the C++ header, where they are comments. The C++ file has no unit test,
//!   and the tests here check `is_decoder_config_supported_or_unknown` and the
//!   enum values.
//! - `callback_timeout_helpers`: the constructor with bound arguments is
//!   `CallbackWithTimeoutHelper::with_bound_args`, and `run_with_reason` takes
//!   the reason of the run and ignores it, as the C++ `RunWithReason` does.
//! - `time_source.h` is a trait that the slice did not have in any crate. It
//!   has the six methods of the C++ interface.
//! - `AudioRenderer` and `VideoRendererSink` are traits. The C++ generic
//!   client and stream types are associated types, as in `media-base-s5`.
//!   The C++ constructors and destructors are not part of the traits; the
//!   implementations have them.
//! - Callbacks: `OnceCallback` is `Box<dyn FnOnce(..)>`, `RepeatingCallback`
//!   is `Rc<dyn Fn(..)>`, and a callback that is posted to a task runner is
//!   a closure that the `TaskQueue` runs.
//! - `AudioBusPoolImpl` is not `Send` or `Sync`, because an `AudioBus` holds
//!   a deleter that is not `Send`.
//! - `Tuneable` reads its feature parameters from an explicit `FeatureList`
//!   instead of the global list.
//! - `NullVideoSink` holds its state in `Rc<RefCell<_>>`, and its tasks hold
//!   weak references, so a task that runs after the sink is dropped does
//!   nothing. A `None` frame from `render` is not passed to `new_frame_cb`.
//! - `VideoRendererSink::paint_single_frame` has no default for
//!   `repaint_duplicate_frame`, because Rust has no default arguments.
//! - `AudioBlockFifo` omits the trace events of the C++ code.
//! - `AudioProcessingMetadata::voice_isolation_effort` is an `Option<f64>`.
//!   The C++ sentinel (NaN, or values out of range) becomes `None`.
//! - `OffloadingAudioEncoder` and `OffloadingVideoEncoder` call the wrapped
//!   encoder on the work runner through a shared `Rc<RefCell<_>>`, and drop it
//!   on the work runner, as the C++ `DeleteSoon` does.
//! - The `ModMapOldest` and `ModMapPrevious` templates take a
//!   `BTreeMap<u64, V>`, the only map kind their user needs.

pub mod audio_block_fifo;
pub mod audio_bus_pool;
pub mod audio_fifo;
pub mod audio_processing_metadata;
pub mod audio_push_fifo;
pub mod audio_renderer;
pub mod callback_timeout_helpers;
pub mod cdm_initialized_promise;
pub mod feedback_signal_accumulator;
pub mod gpu_video_accelerator_factories;
pub mod mod_util;
pub mod null_video_sink;
pub mod offloading_audio_encoder;
pub mod offloading_video_encoder;
pub mod output_protection;
pub mod sample_types;
pub mod stft_voice_isolation;
pub mod time_source;
pub mod tuneable;
pub mod video_renderer_sink;
