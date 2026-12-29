// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/fido_device.h` and `device/fido/fido_device.cc`: the
//! abstraction of one CTAP1.0 or CTAP2.0 device, with its state machine.
//!
//! The C++ class has pure virtual functions (the transport) and virtual
//! functions with a default. The Rust trait [`FidoDevice`] has the same split:
//! a method without a body is pure virtual, and a method with a body is the
//! default. The state that the C++ class keeps in members is in
//! [`FidoDeviceState`], which the implementer stores and returns from
//! [`FidoDevice::state`] and [`FidoDevice::state_mut`].
//!
//! Callbacks that the C++ binds to `GetWeakPtr()` hold a `Weak` reference to
//! the device, and do nothing once the device has been dropped, as the C++
//! `WeakPtr` does.

use std::cell::RefCell;
use std::rc::Weak;

use chromium_base::feature::FeatureList;
use device_fido_s1::fido_constants::{CtapDeviceResponseCode, CtapRequestCommand};
use device_fido_s1::fido_transport_protocol::FidoTransportProtocol;
use device_fido_s1::fido_types::ProtocolVersion;
use device_fido_s5::authenticator_get_info_response::AuthenticatorGetInfoResponse;
use device_fido_s6::device_response_converter::read_ctap_get_info_response;
use device_fido_s7::fido_tunnel_device::FidoTunnelDevice;

/// `FidoDevice::CancelToken`: an opaque value that cancels a submitted
/// request.
pub type CancelToken = u32;

/// `FidoDevice::kInvalidCancelToken`: a token that `DeviceTransact` never
/// returns, so that it can be a placeholder.
pub const INVALID_CANCEL_TOKEN: CancelToken = 0;

/// `FidoDevice::DeviceCallback`: called with the response of the device, or
/// with `None` if there was no response.
pub type DeviceCallback = Box<dyn FnOnce(Option<Vec<u8>>)>;

/// `FidoDevice::State`: the internal state machine of a device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// `kInit`.
    Init,
    /// `kConnecting`: the device is initialising, for example by allocating a
    /// channel ID.
    Connecting,
    /// `kBusy`.
    Busy,
    /// `kReady`.
    Ready,
    /// `kMsgError`: the device rejected the command, parameter or length. It is
    /// used for a rejected CTAP2 GetInfo, and is otherwise a terminal state.
    MsgError,
    /// `kDeviceError`: any other error. This is a terminal state.
    DeviceError,
}

/// The members of `FidoDevice` that the functions of the class read and write.
#[derive(Clone, Debug, PartialEq)]
pub struct FidoDeviceState {
    /// `state_`.
    pub state: State,
    /// `supported_protocol_`.
    pub supported_protocol: ProtocolVersion,
    /// `device_info_`.
    pub device_info: Option<AuthenticatorGetInfoResponse>,
    /// `needs_explicit_wink_`: the device must be sent a specific wink command
    /// to flash when user presence is required.
    pub needs_explicit_wink: bool,
    /// `next_cancel_token_`: the value of the next token. It starts at one, so
    /// that zero can be an invalid value.
    pub next_cancel_token: CancelToken,
}

impl Default for FidoDeviceState {
    fn default() -> Self {
        Self {
            state: State::Init,
            supported_protocol: ProtocolVersion::Unknown,
            device_info: None,
            needs_explicit_wink: false,
            next_cancel_token: INVALID_CANCEL_TOKEN + 1,
        }
    }
}

/// `device::FidoDevice`: a device abstraction for an individual CTAP1.0 or
/// CTAP2.0 device.
///
/// Devices are created with an unknown protocol version. Users call
/// [`FidoDevice::discover_supported_protocol_and_device_info`] to find the
/// capabilities of the device.
pub trait FidoDevice {
    /// The state of the device, as the C++ members.
    fn state(&self) -> &FidoDeviceState;

    /// The state of the device, for writing.
    fn state_mut(&mut self) -> &mut FidoDeviceState;

    /// `DeviceTransact`: sends `command` to the device, and runs `callback`
    /// with the response. The callback must not run before this returns.
    fn device_transact(&mut self, command: Vec<u8>, callback: DeviceCallback) -> CancelToken;

    /// `TryWink`: makes the device wink, and runs `callback` after a successful
    /// wink, or at once if the device does not support winking.
    fn try_wink(&mut self, callback: Box<dyn FnOnce()>) {
        callback();
    }

    /// `Cancel`: cancels the request with `token`. The callback of that request
    /// still runs, perhaps with `Ctap2ErrKeepAliveCancel`.
    fn cancel(&mut self, token: CancelToken);

    /// `GetId`: a unique string for this device.
    fn get_id(&self) -> String;

    /// `GetDisplayName`: a string for a person to see. The default is the ID.
    fn get_display_name(&self) -> String {
        self.get_id()
    }

    /// `DeviceTransport`: the transport that the device uses.
    fn device_transport(&self) -> FidoTransportProtocol;

    /// `GetTunnelDevice`: the caBLE tunnel device, or `None`.
    fn get_tunnel_device(&mut self) -> Option<&mut dyn FidoTunnelDevice> {
        None
    }

    /// `GetWeakPtr`: a weak reference to this device. The implementer holds the
    /// device in an `Rc<RefCell<_>>`, and downgrades that `Rc`.
    fn get_weak_ptr(&self) -> Weak<RefCell<dyn FidoDevice>>;

    /// `DiscoverSupportedProtocolAndDeviceInfo`: sends a speculative
    /// AuthenticatorGetInfo request, and sets the supported protocol and the
    /// device info from the answer. `done` runs when the answer has been read.
    /// If the device has been dropped by then, `done` is dropped too.
    fn discover_supported_protocol_and_device_info(
        &mut self,
        feature_list: &FeatureList,
        done: Box<dyn FnOnce()>,
    ) {
        // The protocol is set to CTAP2 to send the GetInfo request. The callback
        // sets the right value.
        self.state_mut().supported_protocol = ProtocolVersion::Ctap2;
        let weak = self.get_weak_ptr();
        let feature_list = feature_list.clone();
        let command = vec![CtapRequestCommand::AuthenticatorGetInfo as u8];
        let _token = self.device_transact(
            command,
            Box::new(move |response| {
                if let Some(device) = weak.upgrade() {
                    // The device is not borrowed while `done` runs.
                    let proceed = device
                        .borrow_mut()
                        .on_device_info_received(&feature_list, response);
                    if proceed {
                        done();
                    }
                }
            }),
        );
    }

    /// `SupportedProtocolIsInitialized`: whether the supported protocol has been
    /// set, by discovery or by [`FidoDevice::set_supported_protocol`].
    fn supported_protocol_is_initialized(&self) -> bool {
        let state = self.state();
        (state.supported_protocol == ProtocolVersion::U2f && state.device_info.is_none())
            || (state.supported_protocol == ProtocolVersion::Ctap2 && state.device_info.is_some())
    }

    /// `set_supported_protocol`: for tests.
    fn set_supported_protocol(&mut self, supported_protocol: ProtocolVersion) {
        self.state_mut().supported_protocol = supported_protocol;
    }

    /// `supported_protocol()`.
    fn supported_protocol(&self) -> ProtocolVersion {
        self.state().supported_protocol
    }

    /// `device_info()`.
    fn device_info(&self) -> Option<&AuthenticatorGetInfoResponse> {
        self.state().device_info.as_ref()
    }

    /// `is_in_error_state()`.
    fn is_in_error_state(&self) -> bool {
        matches!(self.state().state, State::MsgError | State::DeviceError)
    }

    /// `state_for_testing()`.
    fn state_for_testing(&self) -> State {
        self.state().state
    }

    /// `SetStateForTesting()`.
    fn set_state_for_testing(&mut self, state: State) {
        self.state_mut().state = state;
    }

    /// `NoSilentRequests()`: true if the device does not support requests with
    /// `up=false`. caBLE devices do not.
    fn no_silent_requests(&self) -> bool {
        self.device_transport() == FidoTransportProtocol::Hybrid
    }

    /// `OnDeviceInfoReceived()`. Reads the answer to the GetInfo request of
    /// [`FidoDevice::discover_supported_protocol_and_device_info`]. The device
    /// supports CTAP2 if the answer lists it; otherwise it is a U2F device, and
    /// it needs an explicit wink.
    ///
    /// Returns false if the device is in the `DeviceError` state, in which case
    /// the caller drops `done`, as the C++ returns without running it. The
    /// caller runs `done` itself, after the borrow of the device has ended.
    fn on_device_info_received(
        &mut self,
        feature_list: &FeatureList,
        response: Option<Vec<u8>>,
    ) -> bool {
        if self.state().state == State::DeviceError {
            return false;
        }
        self.state_mut().state = State::Ready;

        let get_info_response =
            response.and_then(|bytes| read_ctap_get_info_response(feature_list, &bytes));
        match get_info_response {
            Some(info) if info.versions.contains(&ProtocolVersion::Ctap2) => {
                let state = self.state_mut();
                state.supported_protocol = ProtocolVersion::Ctap2;
                state.device_info = Some(info);
            }
            _ => {
                let state = self.state_mut();
                state.supported_protocol = ProtocolVersion::U2f;
                state.needs_explicit_wink = true;
            }
        }
        true
    }

    /// `SetDeviceInfo()`.
    fn set_device_info(&mut self, device_info: AuthenticatorGetInfoResponse) {
        self.state_mut().device_info = Some(device_info);
    }
}

/// `FidoDevice::IsStatusForUnrecognisedCredentialID()`: true if `status`, in
/// response to a CTAP2 GetAssertion command, says that none of the credential
/// IDs was recognised.
pub fn is_status_for_unrecognised_credential_id(status: CtapDeviceResponseCode) -> bool {
    matches!(
        status,
        CtapDeviceResponseCode::Ctap2ErrInvalidCredential
            | CtapDeviceResponseCode::Ctap2ErrNoCredentials
            | CtapDeviceResponseCode::Ctap2ErrLimitExceeded
            | CtapDeviceResponseCode::Ctap2ErrRequestTooLarge
            // Some alwaysUv devices return this, even for up=false. See
            // crbug.com/1443039.
            | CtapDeviceResponseCode::Ctap2ErrPinRequired
    )
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::cell::RefCell;
    use std::rc::{Rc, Weak};

    use device_fido_s1::fido_transport_protocol::FidoTransportProtocol;

    use super::{CancelToken, DeviceCallback, FidoDevice, FidoDeviceState};

    /// A device that records the commands that it is sent, and keeps the
    /// callback of the last command, so that a test can answer it.
    pub struct FakeDevice {
        pub state: FidoDeviceState,
        pub sent: Vec<Vec<u8>>,
        pub pending: Option<DeviceCallback>,
        pub cancelled: Vec<CancelToken>,
        pub transport: FidoTransportProtocol,
        weak_self: Weak<RefCell<FakeDevice>>,
    }

    impl FakeDevice {
        /// A device in its initial state, held in an `Rc` that the device can
        /// downgrade.
        pub fn new() -> Rc<RefCell<FakeDevice>> {
            Rc::new_cyclic(|weak| {
                RefCell::new(FakeDevice {
                    state: FidoDeviceState::default(),
                    sent: Vec::new(),
                    pending: None,
                    cancelled: Vec::new(),
                    transport: FidoTransportProtocol::UsbHumanInterfaceDevice,
                    weak_self: weak.clone(),
                })
            })
        }
    }

    impl FidoDevice for FakeDevice {
        fn state(&self) -> &FidoDeviceState {
            &self.state
        }

        fn state_mut(&mut self) -> &mut FidoDeviceState {
            &mut self.state
        }

        fn device_transact(&mut self, command: Vec<u8>, callback: DeviceCallback) -> CancelToken {
            self.sent.push(command);
            self.pending = Some(callback);
            let token = self.state.next_cancel_token;
            self.state.next_cancel_token = self.state.next_cancel_token.wrapping_add(1);
            token
        }

        fn cancel(&mut self, token: CancelToken) {
            self.cancelled.push(token);
        }

        fn get_id(&self) -> String {
            "fake".to_string()
        }

        fn device_transport(&self) -> FidoTransportProtocol {
            self.transport
        }

        fn get_weak_ptr(&self) -> Weak<RefCell<dyn FidoDevice>> {
            self.weak_self.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use chromium_base::feature::FeatureList;
    use device_fido_s1::fido_constants::CtapDeviceResponseCode;
    use device_fido_s1::fido_types::ProtocolVersion;

    use super::test_support::FakeDevice;
    use super::*;

    #[test]
    fn discovery_sends_get_info_and_reads_u2f_without_answer() {
        let device = FakeDevice::new();
        let done = Rc::new(Cell::new(false));
        let done_flag = done.clone();
        device
            .borrow_mut()
            .discover_supported_protocol_and_device_info(
                &FeatureList::default(),
                Box::new(move || done_flag.set(true)),
            );
        // The GetInfo command is sent, and the protocol is CTAP2 until the answer.
        assert_eq!(device.borrow().sent, vec![vec![0x04]]);
        assert_eq!(device.borrow().supported_protocol(), ProtocolVersion::Ctap2);

        let callback = device.borrow_mut().pending.take();
        if let Some(callback) = callback {
            callback(None);
        }
        assert!(done.get());
        let state = device.borrow();
        assert_eq!(state.supported_protocol(), ProtocolVersion::U2f);
        assert!(state.state().needs_explicit_wink);
        assert_eq!(state.state().state, State::Ready);
        assert!(state.device_info().is_none());
    }

    #[test]
    fn discovery_done_is_dropped_when_device_is_in_error() {
        let device = FakeDevice::new();
        device
            .borrow_mut()
            .set_state_for_testing(State::DeviceError);
        let done = Rc::new(Cell::new(false));
        let done_flag = done.clone();
        let proceed = device
            .borrow_mut()
            .on_device_info_received(&FeatureList::default(), None);
        if proceed {
            done_flag.set(true);
        }
        assert!(!done.get());
        assert_eq!(device.borrow().state_for_testing(), State::DeviceError);
    }

    #[test]
    fn unrecognised_credential_statuses() {
        assert!(is_status_for_unrecognised_credential_id(
            CtapDeviceResponseCode::Ctap2ErrNoCredentials
        ));
        assert!(is_status_for_unrecognised_credential_id(
            CtapDeviceResponseCode::Ctap2ErrPinRequired
        ));
        assert!(!is_status_for_unrecognised_credential_id(
            CtapDeviceResponseCode::Success
        ));
    }

    #[test]
    fn no_silent_requests_only_for_hybrid_transport() {
        let device = FakeDevice::new();
        assert!(!device.borrow().no_silent_requests());
        device.borrow_mut().transport = FidoTransportProtocol::Hybrid;
        assert!(device.borrow().no_silent_requests());
    }

    #[test]
    fn display_name_defaults_to_id() {
        let device = FakeDevice::new();
        assert_eq!(device.borrow().get_display_name(), "fake");
    }
}
