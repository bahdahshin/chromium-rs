// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `media/base`, with some of
//! `media/audio`, `media/webrtc`, `chrome/services/sharing/webrtc`,
//! `chrome/common/readaloud` and `chrome/updater/ipc`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `media/base/audio_discard_helper.{h,cc}`: [`audio_discard_helper`]
//! - `media/base/byte_queue.{h,cc}`: [`byte_queue`]
//! - `media/base/callback_registry.h`: [`callback_registry`]
//! - `media/base/cdm_context.{h,cc}`: [`cdm_context`]
//! - `media/base/decoder_buffer_queue.{h,cc}`: [`decoder_buffer_queue`]
//! - `media/base/decryptor.{h,cc}`: [`decryptor`]
//! - `media/base/frame_buffer_pool.{h,cc}`: [`frame_buffer_pool`]
//! - `media/base/hdr_metadata_reordering_map.{h,cc}`: [`hdr_metadata_reordering_map`]
//! - `media/base/pipeline.h`: [`pipeline`]
//! - `media/base/pipeline_metadata.h`: [`pipeline_metadata`]
//! - `media/base/supported_video_decoder_config.{h,cc}`: [`supported_video_decoder_config`]
//! - `media/base/video_renderer.{h,cc}`: [`video_renderer`]
//! - `media/base/time_source.h`: only its `WallClockTimeCB` type, in [`video_renderer`]
//! - `media/base/test_helpers.cc`: the parts that the tests use, in `test_helpers`
//! - `media/audio/audio_io.{h,cc}`: [`audio_io`]
//! - `media/audio/audio_system.{h,cc}`: [`audio_system`]
//! - `media/webrtc/ml_model_handle.h`: [`ml_model_handle`]
//! - `chrome/services/sharing/webrtc/p2p_socket_client.{h,cc}`: [`p2p_socket_client`]
//! - `chrome/common/readaloud/read_aloud_constants.h`: [`read_aloud_constants`]
//!
//! ## Not ported
//!
//! - `FrameBufferPool::FrameBufferMemoryDumpProviderImpl`: the registration with
//!   the tracing memory-dump system is done through the trait
//!   [`frame_buffer_pool::MemoryDumpRegistrar`], which the caller supplies with
//!   [`frame_buffer_pool::FrameBufferPool::new_with_memory_dump_registrar`]. The
//!   pool creates and registers the provider at its first `get_frame_buffer()`,
//!   and hands it to the registrar at `shutdown()`. The C++
//!   `MemoryDumpManager` itself is in no crate, because no crate has
//!   `base/trace_event`. [`frame_buffer_pool::FrameBufferMemoryDumpProvider::on_memory_dump`]
//!   writes the dumps through the trait [`frame_buffer_pool::ProcessMemoryDump`].
//! - The log messages of `AudioDiscardHelper` (`DLOG`, `DVLOG`): the debug
//!   warning of `WarnOnNonMonotonicTimestamps`, and the messages of
//!   `process_buffers`. The checks that lead to a return value are kept, with the
//!   same return values. The timestamp check of `WarnOnNonMonotonicTimestamps`
//!   is kept in `AudioDiscardHelper::process_buffers`.
//! - `CdmContext::GetMediaFoundationCdmProxy` (Windows only),
//!   `CdmContext::GetMediaCryptoContext` (Android only) and
//!   `CdmContext::GetFuchsiaCdmContext` (Fuchsia only).
//! - `chrome/updater/ipc/update_service_dialer.h`: it has only `#include` lines,
//!   so nothing is ported from it. Its platform header
//!   `update_service_dialer_posix.h` is in no slice.
//!
//! ## Tests not ported
//!
//! None. Each of the 65 C++ `TEST` and `TEST_F` cases of the six unit test
//! files has a Rust test with the corresponding name. The extra tests in this
//! crate were added for the Rust behavior and are not C++ cases.
//!
//! ## Differences from the C++
//!
//! - [`callback_registry::CallbackRegistry`]: the callbacks take their
//!   arguments by value, because Rust has no reference parameters that the
//!   posted callbacks can keep. `Clone` shares the registry. Dropping a
//!   registration unregisters its callback.
//! - [`decoder_buffer_queue::DecoderBufferQueue`]: the queue holds
//!   `Rc<DecoderBuffer>`, and `front()` returns a shared reference. The C++
//!   returns a mutable reference. The C++ move is `std::mem::take`, which leaves
//!   an empty queue behind.
//! - [`byte_queue::ByteQueue`]: a `Vec<u8>` with an offset. `pop` panics on a
//!   negative or too large count.
//! - [`frame_buffer_pool::FrameBufferPool`]: it is used through an `Arc`, and
//!   the frame callbacks hold a reference to it. The dump provider holds the
//!   pool, and `shutdown()` hands the provider to the registrar, which releases
//!   it. Buffers are always zeroed on
//!   allocation, because Rust has no uninitialized bytes to hand out.
//!   `STALE_FRAME_LIMIT_SECS` is `kStaleFrameLimitSecs`.
//! - [`decryptor::Decryptor`] and [`pipeline::Pipeline`]: the types that no crate
//!   provides, such as the demuxer and the decoder, are associated types. The
//!   C++ raw pointers are `&mut` borrows. The C++ `Client` class is the trait
//!   [`pipeline::PipelineClient`].
//! - [`audio_io`] and [`video_renderer`]: the C++ out parameters become return
//!   values. The C++ `OnMoreData` overload with `is_mixing` is
//!   `on_more_data_mixing`.
//! - [`ml_model_handle::MlModelHandle`]: the TFLite model type is an associated
//!   type, because no crate provides it.
//! - [`p2p_socket_client::P2PSocketClient`]: the state is shared through an
//!   `Rc<RefCell<..>>`, and the mojom receiver holds a `Weak` to it, which avoids
//!   a reference cycle. The delegate is owned, where the C++ keeps a raw
//!   pointer. The random socket id comes from the `SecureRandom` that `new`
//!   takes. `Init` and `SetOption` pass the socket type and the option kind as
//!   the C++ enum values, in the mojom `P2PSocketType` and `P2PSocketOption`
//!   structs of chromium-mojom.
//! - [`callback_registry::CallbackRegistry`] also takes the `RemotePoster` of
//!   the thread that a callback must run on, because the C++ posts to the
//!   current default task runner, which Rust has no global for.
//! - [`audio_system::wrap_callback_with_device_name_localization`] takes the
//!   localized strings as a parameter. The C++ reads them from a global.
//! - [`pipeline::Pipeline::set_cdm`] takes the CDM context by reference. The
//!   C++ takes a pointer, so no null CDM context can be passed.
//! - [`read_aloud_constants`]: the constants are `const` items. The C++ `size_t`
//!   constants are `usize`.
//! - [`p2p_socket_client`]: an IP address whose length is not 0, 4 or 16 is
//!   rejected as the C++ mojom traits reject it. The message is dropped, the
//!   pipe delivers no later message, and the connection error runs in a later
//!   task of the queue, as the C++ runs `OnConnectionError` after it closes the
//!   pipe. The Rust version does not close the pipe itself, so a later
//!   disconnect of the network service runs the same error handler again.

pub mod audio_discard_helper;
pub mod audio_io;
pub mod audio_system;
pub mod byte_queue;
pub mod callback_registry;
pub mod cdm_context;
pub mod decoder_buffer_queue;
pub mod decryptor;
pub mod frame_buffer_pool;
pub mod hdr_metadata_reordering_map;
pub mod ml_model_handle;
pub mod p2p_socket_client;
pub mod pipeline;
pub mod pipeline_metadata;
pub mod read_aloud_constants;
pub mod supported_video_decoder_config;
#[cfg(test)]
mod test_helpers;
pub mod time_util;
pub mod video_renderer;
