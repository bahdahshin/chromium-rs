// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/web_history_service_observer.h`.

/// `history::WebHistoryServiceObserver`: observes actions of the web history
/// service. Only history expiration is supported.
pub trait WebHistoryServiceObserver {
    /// Called when the state of the history sync has changed.
    fn on_web_history_enabled(&mut self, _enabled: bool) {}

    /// Called after a successful web history deletion request. This could be
    /// a partial or a complete deletion of the history.
    fn on_web_history_deleted(&mut self);
}
