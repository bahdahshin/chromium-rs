// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `gpu/command_buffer/client` and
//! `gpu/command_buffer/service`, and of two media filters that the GPU
//! command buffer slice includes.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `gpu/command_buffer/client/client_transfer_cache.h` and `.cc`:
//!   [`client_transfer_cache`]
//! - `gpu/command_buffer/client/implementation_base.h` and `.cc`:
//!   [`implementation_base`]. The query tracker is created by
//!   `ImplementationBase::initialize_with_client` and `initialize`, and the
//!   client is set through the owner's `GpuControlClient`.
//! - `gpu/command_buffer/service/memory_tracking.h` and `.cc`:
//!   [`memory_tracking`]
//! - `gpu/ipc/common/gpu_peak_memory.h` (the part that the memory tracker
//!   needs): [`gpu_peak_memory`]
//! - `media/filters/decoder_stream_traits.h` and `.cc`:
//!   [`decoder_stream_traits`]
//! - `media/filters/hls_demuxer_status.h`: [`hls_demuxer_status`]
//! - `media/filters/hls_data_source_provider.h` and `.cc`, except the tracing:
//!   [`hls_data_source_provider`]
//!
//! ## Not ported
//!
//! - `media/filters/hls_data_source_provider_impl.h` and `.cc`: they are not
//!   in this slice.
//! - `media/filters/hls_data_source_provider.cc`: `GetTracingTrack` and the
//!   `TRACE_EVENT_BEGIN` and `TRACE_EVENT_END` calls in
//!   `HlsDataSourceStream::LockStreamForWriting` and
//!   `UnlockStreamPostWrite`. They are perfetto tracing, and `chromium-base`
//!   has no tracing API to take them to. The rest of the file is ported.
//! - `ImplementationBase::initialize` does not set the GPU control client.
//!   Use `initialize_with_client`, which does, before the transfer buffer is
//!   set up, as the C++ does.
//! - The trace events (`TRACE_EVENT0`) in `ImplementationBase::Initialize`,
//!   `WaitForCmd` and `GetBucketContents` are not ported: they are tracing
//!   only, and `chromium-base` has no tracing API to take them to.
//! - `ImplementationBase` does not implement the `ContextSupport` and
//!   `GpuControlClient` interfaces. The owner does both, since they need the
//!   object to be shared.
//! - The query tracker's `QuerySync` objects are the ones that the
//!   `gpu-command-buffer-client-6` crate defines, which are process-local.
//!   The allocator gives them the shared memory block, but nothing writes
//!   the sync values into that memory. No test exercises the query tracker
//!   wiring of `ImplementationBase`.
//! - `MemoryTracker` does not have its perfetto counter track.
//! - The `base::Lock` of `ClientTransferCache` is not ported; see that module.
//!
//! ## Tests not ported
//!
//! - `media/filters/decoder_stream_traits_unittest.cc`: all of its tests are
//!   ported in `decoder_stream_traits_tests`.
//!
//! ## Differences from the C++
//!
//! - Sync tokens and buckets are byte slices. A bucket string is bytes, not a
//!   UTF-8 `String`.
//! - The `HlsDataSourceStream` does not check its sequence, and has no weak
//!   pointers. Its destruction callback runs in `Drop`.
//! - The decoder stream traits take the decoder as `Rc<RefCell<dyn ...>>`. The
//!   initialization callback reads the decoder type through a `try_borrow`,
//!   so a decoder that calls `init_cb` from inside `initialize` does not
//!   record its type.
//! - `DecoderStreamTraits<AUDIO>` and `<VIDEO>` are the two structs
//!   `AudioDecoderStreamTraits` and `VideoDecoderStreamTraits`.
//! - `ImplementationBase::drop` clears the GPU control client, as the C++
//!   destructor does.

pub mod client_transfer_cache;
pub mod decoder_stream_traits;
#[cfg(test)]
mod decoder_stream_traits_tests;
pub mod gpu_peak_memory;
pub mod hls_data_source_provider;
#[cfg(test)]
mod hls_data_source_provider_tests;
pub mod hls_demuxer_status;
pub mod implementation_base;
pub mod memory_tracking;
#[cfg(test)]
mod memory_tracking_tests;
