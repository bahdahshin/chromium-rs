// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/quick_pair/pairing/pairer_broker.h`.
//!
//! The header has only pure virtual methods and the observer, so the port is
//! the traits [`PairerBroker`] and [`PairerBrokerObserver`]. The implementation
//! is in another file, which the caller supplies.

use std::rc::Rc;

use ash_constants_s3::account_key_failure::AccountKeyFailure;
use ash_constants_s3::pair_failure::PairFailure;
use content_common_s1::quick_pair_device::Device;

/// `PairerBroker::Observer`. Every method does nothing by default, as in C++.
pub trait PairerBrokerObserver {
    /// `OnPairingStart`.
    fn on_pairing_start(&self, _device: &Rc<Device>) {}

    /// `OnHandshakeComplete`.
    fn on_handshake_complete(&self, _device: &Rc<Device>) {}

    /// `OnDevicePaired`.
    fn on_device_paired(&self, _device: &Rc<Device>) {}

    /// `OnAccountKeyWrite`. `error` is `None` when the write succeeded.
    fn on_account_key_write(&self, _device: &Rc<Device>, _error: Option<AccountKeyFailure>) {}

    /// `OnDisplayPasskey`. The device name is UTF-16, as `std::u16string` is.
    fn on_display_passkey(&self, _device_name: &[u16], _passkey: u32) {}

    /// `OnPairingComplete`.
    fn on_pairing_complete(&self, _device: &Rc<Device>) {}

    /// `OnPairFailure`.
    fn on_pair_failure(&self, _device: &Rc<Device>, _failure: PairFailure) {}
}

/// `ash::quick_pair::PairerBroker`: the entry point of the pairing component.
/// It brokers the pairing calls to the pairer, and tells its observers about
/// the results.
pub trait PairerBroker {
    /// `AddObserver`.
    fn add_observer(&self, observer: &Rc<dyn PairerBrokerObserver>);

    /// `RemoveObserver`.
    fn remove_observer(&self, observer: &Rc<dyn PairerBrokerObserver>);

    /// `PairDevice`.
    fn pair_device(&self, device: Rc<Device>);

    /// `IsPairing`.
    fn is_pairing(&self) -> bool;

    /// `StopPairing`.
    fn stop_pairing(&self);
}
