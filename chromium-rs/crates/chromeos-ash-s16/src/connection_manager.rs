// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/public/cpp/client/connection_manager.{h,cc}`.

use std::fmt;
use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_base::time::Time;
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel_types::{
    FileTransferUpdate, PayloadFiles,
};

/// `ConnectionManager::Status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Status {
    /// Disconnected from the multidevice host.
    Disconnected,
    /// Initiating a connection to the multidevice host.
    Connecting,
    /// Connected to the multidevice host.
    Connected,
}

/// Writes `[Connecting]`, `[Connected]` or `[Disconnected]`, as the C++
/// `operator<<` does.
impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Status::Connecting => "[Connecting]",
            Status::Connected => "[Connected]",
            Status::Disconnected => "[Disconnected]",
        };
        f.write_str(text)
    }
}

/// `ConnectionManager::Observer`.
pub trait ConnectionManagerObserver {
    /// Called when the status has changed. Use `get_status` for the new status.
    fn on_connection_status_changed(&self) {}
    /// Called when a payload message has been received.
    fn on_message_received(&self, _payload: &[u8]) {}
}

/// The observers that every `ConnectionManager` has.
#[derive(Default)]
pub struct ConnectionManagerBase {
    observer_list: ObserverList<dyn ConnectionManagerObserver>,
}

/// Responsible for creating and maintaining a connection to the user's
/// multidevice host.
pub trait ConnectionManager {
    /// The observers that the subclass keeps, as the C++ base class does.
    fn base(&self) -> &ConnectionManagerBase;

    /// The current status.
    fn get_status(&self) -> Status;

    /// Initiates a connection to the multidevice host with medium priority
    /// using Nearby. Returns whether the attempt was initiated.
    fn attempt_nearby_connection(&self) -> bool;

    /// Cancels an ongoing connection attempt. Does nothing when there is none.
    fn disconnect(&self);

    /// Sends a message with `payload`.
    fn send_message(&self, payload: &[u8]);

    /// Registers `payload_files` to receive an incoming file transfer with
    /// `payload_id`. `registration_result_callback` gets `true` when the file
    /// was registered, and `false` when the registration failed or when this
    /// is not supported by the connection type. The progress of the transfer
    /// goes to `file_transfer_update_callback` once the registration succeeded.
    fn register_payload_file(
        &self,
        payload_id: i64,
        payload_files: PayloadFiles,
        file_transfer_update_callback: Box<dyn FnMut(FileTransferUpdate)>,
        registration_result_callback: Box<dyn FnOnce(bool)>,
    );

    /// Gives the time when the host was last seen, or `None`.
    fn get_host_last_seen_timestamp(&self, callback: Box<dyn FnOnce(Option<Time>)>);

    /// Adds `observer`. Adding it again has no effect.
    fn add_observer(&self, observer: &Rc<dyn ConnectionManagerObserver>) {
        self.base().observer_list.add(observer);
    }

    /// Removes `observer`.
    fn remove_observer(&self, observer: &Rc<dyn ConnectionManagerObserver>) {
        self.base().observer_list.remove(observer);
    }

    /// Tells the observers that the status has changed.
    fn notify_status_changed(&self) {
        self.base()
            .observer_list
            .notify(|observer| observer.on_connection_status_changed());
    }

    /// Tells the observers about `payload`.
    fn notify_message_received(&self, payload: &[u8]) {
        self.base()
            .observer_list
            .notify(|observer| observer.on_message_received(payload));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_display() {
        assert_eq!(Status::Connecting.to_string(), "[Connecting]");
        assert_eq!(Status::Connected.to_string(), "[Connected]");
        assert_eq!(Status::Disconnected.to_string(), "[Disconnected]");
    }
}
