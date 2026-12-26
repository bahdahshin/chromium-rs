// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/events/protocol_event_observer.h`.

use super::protocol_event::ProtocolEvent;

/// Is told about each protocol event. The `base::CheckedObserver` of the C++ is
/// not ported: the owner keeps the observer alive while it is registered.
pub trait ProtocolEventObserver {
    /// `OnProtocolEvent`.
    fn on_protocol_event(&mut self, event: &dyn ProtocolEvent);
}
