// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/proximity_auth/remote_device_life_cycle.h`
//! and `.cc`.
//!
//! The header declares the interface only. The implementation is not in this
//! crate, so the transitions between the states are not described here.

use std::fmt;
use std::rc::Rc;

use chromeos_ash_s4::remote_device_ref::RemoteDeviceRef;
use chromeos_ash_s5::proximity_auth::messenger::Messenger;

/// The states of the life cycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    Stopped,
    FindingConnection,
    Authenticating,
    SecureChannelEstablished,
    AuthenticationFailed,
}

/// `RemoteDeviceLifeCycle::Observer`.
pub trait Observer {
    /// The state of the life cycle changed.
    fn on_life_cycle_state_changed(&self, old_state: State, new_state: State);
}

/// Controls connecting to and authenticating with one remote device.
///
/// The channel and messenger types are associated types, since the channel type
/// is not in any crate and the messenger is a trait in another crate.
pub trait RemoteDeviceLifeCycle {
    /// `ash::secure_channel::ClientChannel`.
    type Channel: ?Sized;

    /// The messenger, which is `chromeos_ash_s5`'s
    /// `proximity_auth::messenger::Messenger`.
    type Messenger: Messenger + ?Sized;

    /// Starts the life cycle.
    fn start(&self);

    /// The remote device that this life cycle manages.
    fn get_remote_device(&self) -> RemoteDeviceRef;

    /// The active channel, or `None` while the device is not connected.
    fn get_channel(&self) -> Option<&Self::Channel>;

    /// The current state.
    fn get_state(&self) -> State;

    /// The messenger, or `None` if there is none (C++ returns a null pointer).
    fn get_messenger(&self) -> Option<&Self::Messenger>;

    fn add_observer(&self, observer: &Rc<dyn Observer>);

    fn remove_observer(&self, observer: &Rc<dyn Observer>);
}

/// `operator<<(std::ostream&, RemoteDeviceLifeCycle::State)`.
impl fmt::Display for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Stopped => "[stopped]",
            Self::FindingConnection => "[finding connection]",
            Self::Authenticating => "[authenticating]",
            Self::SecureChannelEstablished => "[secure channel established]",
            Self::AuthenticationFailed => "[authentication failed]",
        })
    }
}
