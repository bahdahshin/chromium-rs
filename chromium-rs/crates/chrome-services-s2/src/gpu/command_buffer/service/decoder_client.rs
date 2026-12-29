// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/command_buffer/service/decoder_client.h`.
//!
//! `DecoderClient` is an interface. The methods take `&self`, as the decoder
//! and the client share one object, so an implementation that keeps state uses
//! interior mutability.

use url_s2::gurl::GURL;

use crate::gpu::ipc::common::gpu_disk_cache_type::GpuDiskCacheType;

/// `gpu::DecoderClient`.
pub trait DecoderClient {
    /// Prints a message (error or warning) to the console.
    fn on_console_message(&self, id: i32, message: &[u8]);

    /// Caches a blob (shader intermediates, shader bytecodes, pipelines and so
    /// on) in persistent storage.
    fn cache_blob(&self, cache_type: GpuDiskCacheType, key: &[u8], blob: &[u8]);

    /// Called when the decoder releases a fence sync. Allows the client to
    /// reschedule waiting decoders.
    fn on_fence_sync_release(&self, release: u64);

    /// Called when the decoder needs to be descheduled while it waits for a fence
    /// completion. The client deschedules the command buffer before it returns,
    /// and then calls `PerformPollingWork` periodically.
    fn on_deschedule_until_finished(&self);

    /// Called from `PerformPollingWork` when the decoder needs to be rescheduled,
    /// because the fence completed.
    fn on_reschedule_after_finished(&self);

    /// Notifies the client that the shared GrContext may have been used by this
    /// decoder, so that its GPU memory should be cleaned up.
    fn schedule_gr_context_cleanup(&self);

    /// `SetActiveURL(url)`. The default does nothing.
    fn set_active_url(&self, url: GURL) {
        let _ = url;
    }

    /// Passes a variable-size block of data from the decoder to the client.
    fn handle_return_data(&self, data: &[u8]);
}
