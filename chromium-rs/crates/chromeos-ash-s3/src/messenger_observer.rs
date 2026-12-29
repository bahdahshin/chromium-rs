// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/proximity_auth/messenger_observer.h`.

/// `proximity_auth::MessengerObserver`: observes the events of a Messenger.
///
/// The C++ `RemoteStatusUpdate` is declared in `messenger.h`, which is not in
/// this crate, so the observer names it as an associated type. Each method
/// does nothing by default, as in C++.
pub trait MessengerObserver {
    /// The `RemoteStatusUpdate` of the Messenger.
    type RemoteStatusUpdate;

    /// `OnUnlockEventSent(success)`: an "Easy Unlock used" local event message
    /// completed. `success` is true iff the event was sent.
    fn on_unlock_event_sent(&mut self, _success: bool) {}

    /// `OnRemoteStatusUpdate(status_update)`: a RemoteStatusUpdate was received.
    fn on_remote_status_update(&mut self, _status_update: &Self::RemoteStatusUpdate) {}

    /// `OnUnlockResponse(success)`: a response to an `unlock_request` was
    /// received. `success` is true iff the request was made successfully.
    fn on_unlock_response(&mut self, _success: bool) {}

    /// `OnDisconnected()`: the underlying secure channel disconnected.
    fn on_disconnected(&mut self) {}
}
