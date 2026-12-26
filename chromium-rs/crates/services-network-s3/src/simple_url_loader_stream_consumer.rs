// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/public/cpp/simple_url_loader_stream_consumer.h`.
//!
//! The C++ class has only pure virtual methods, so it is a trait. All methods
//! are called on the sequence where the loader was started, and the loader may
//! be dropped in any of them.

/// `network::SimpleURLLoaderStreamConsumer`: receives the body of a
/// `SimpleURLLoader` as it arrives.
pub trait SimpleURLLoaderStreamConsumer {
    /// Called as body data is received. More data is not read until `resume`
    /// is called. It is safe to call `resume` at once, and to drop the loader in
    /// the call. `data` is valid only during the call, and it is never empty.
    ///
    /// If the request fails, all the data received so far is passed here before
    /// `on_complete`, even when partial responses are errors.
    fn on_data_received(&mut self, data: &[u8], resume: Box<dyn FnOnce()>);

    /// Called on success or error. By default `success` is true only for a 2xx
    /// response with the whole body. Partial responses and HTTP errors change
    /// that, as the loader is configured. When the loader retries, this is called
    /// after the last retry only.
    fn on_complete(&mut self, success: bool);

    /// Called before the loader retries, when retries are enabled. If data was
    /// already received, the whole response of the retry is passed to
    /// `on_data_received` again, and the partial data must be discarded. The
    /// retry does not start until `start_retry` is called, now or later. It is
    /// safe to drop the loader during this call.
    fn on_retry(&mut self, start_retry: Box<dyn FnOnce()>);
}
