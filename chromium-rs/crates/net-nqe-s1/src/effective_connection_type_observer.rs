// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/nqe/effective_connection_type_observer.h`.

use crate::effective_connection_type::EffectiveConnectionType;

/// `EffectiveConnectionTypeObserver`: observes changes in the effective
/// connection type.
///
/// The network quality estimator computes the effective connection type once
/// in every recomputation interval. When the connection type of the device
/// changes, it is recomputed at once. Observers are notified only when the
/// computed type differs from the one previously notified.
pub trait EffectiveConnectionTypeObserver {
    /// Notifies the observer of a change in the effective connection type.
    fn on_effective_connection_type_changed(&self, type_: EffectiveConnectionType);
}
