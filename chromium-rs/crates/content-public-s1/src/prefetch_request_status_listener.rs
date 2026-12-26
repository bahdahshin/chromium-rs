// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/prefetch_request_status_listener.h`.

/// `content::PrefetchRequestStatusListener`. The methods take `&self`, so an
/// implementation keeps its state in a cell.
pub trait PrefetchRequestStatusListener {
    /// The prefetch request failed to start.
    fn on_prefetch_start_failed_generic(&self);
    /// An outgoing prefetch request is deemed to be a duplicate (based on
    /// prefetch cache heuristics) and will therefore not be sent.
    fn on_prefetch_start_failed_duplicate(&self);
    /// The prefetch response has been fetched. This is only emitted for the
    /// final response (i.e. after all redirects).
    fn on_prefetch_response_completed(&self);
    /// There is an error with the prefetch response that is not server related.
    fn on_prefetch_response_error(&self);
    /// The server returned an error status code for a prefetch request (e.g.
    /// 500). `response_code` is the HTTP response code from the server.
    fn on_prefetch_response_server_error(&self, response_code: i32);
}
