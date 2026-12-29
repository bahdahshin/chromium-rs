// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/proximity_auth/messenger.h`.

use std::rc::Rc;

/// A messenger for the Easy Unlock protocol. It parses events from the remote
/// device and sends events for the local device.
///
/// The observer type (`proximity_auth::MessengerObserver`) and the channel type
/// (`ash::secure_channel::ClientChannel`) are not in this crate's dependencies.
/// They are associated types, which the implementation supplies.
pub trait Messenger {
    /// `proximity_auth::MessengerObserver`.
    type Observer: ?Sized;

    /// `ash::secure_channel::ClientChannel`.
    type Channel: ?Sized;

    /// Adds an observer for messenger events.
    fn add_observer(&self, observer: &Rc<Self::Observer>);

    /// Removes an observer for messenger events.
    fn remove_observer(&self, observer: &Rc<Self::Observer>);

    /// Sends an unlock event message to the remote device.
    fn dispatch_unlock_event(&self);

    /// Sends a simple request to the remote device to unlock the screen.
    /// `OnUnlockResponse` is called for each observer when the response is
    /// returned.
    fn request_unlock(&self);

    /// Returns the channel, or `None` where the C++ returns a null pointer.
    fn get_channel(&self) -> Option<&Self::Channel>;
}
