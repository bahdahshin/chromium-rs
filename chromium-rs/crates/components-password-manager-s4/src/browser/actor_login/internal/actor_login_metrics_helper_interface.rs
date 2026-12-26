// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/actor_login/internal/actor_login_metrics_helper_interface.h`.

/// `actor_login::ActorLoginMetricsHelperInterface`: records metrics of a
/// get-credentials request. The implementation is not in this crate.
pub trait ActorLoginMetricsHelperInterface {
    /// Records whether deduplication occurred during a get credentials request.
    fn record_deduplication_occurred(&mut self, deduplication_occurred: bool);
}
