// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/invalidations/invalidations_listener.h`.

/// `InvalidationsListener`.
pub trait InvalidationsListener {
    /// `OnInvalidationReceived`: called on each invalidation. The payload is
    /// passed as it is, without parsing.
    fn on_invalidation_received(&mut self, payload: &[u8]);
}
