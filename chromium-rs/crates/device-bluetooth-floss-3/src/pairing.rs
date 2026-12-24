// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! State of one pairing with a remote device (`BluetoothPairingFloss`).

/// What the local user is expected to answer next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PairingExpectation {
    None,
    PinCode,
    Passkey,
    Confirmation,
}

/// An ongoing pairing process.
///
/// `P` is the pairing delegate handle. In C++ it is a raw
/// `device::BluetoothDevice::PairingDelegate*` that the pairing does not own.
/// The port stores the handle as given. `None` means no delegate, which is
/// also the state after [`BluetoothPairingFloss::cancel`].
#[derive(Debug)]
pub struct BluetoothPairingFloss<P> {
    pairing_delegate: Option<P>,
    is_active: bool,
    pairing_expectation: PairingExpectation,
}

impl<P> BluetoothPairingFloss<P> {
    /// Creates an active pairing with no pending user interaction.
    pub fn new(pairing_delegate: Option<P>) -> Self {
        Self {
            pairing_delegate,
            is_active: true,
            pairing_expectation: PairingExpectation::None,
        }
    }

    /// The pairing delegate, or `None` after `cancel`.
    pub fn pairing_delegate(&self) -> Option<&P> {
        self.pairing_delegate.as_ref()
    }

    pub fn pairing_expectation(&self) -> PairingExpectation {
        self.pairing_expectation
    }

    pub fn set_pairing_expectation(&mut self, expectation: PairingExpectation) {
        self.pairing_expectation = expectation;
    }

    pub fn set_active(&mut self, is_active: bool) {
        self.is_active = is_active;
    }

    pub fn active(&self) -> bool {
        self.is_active
    }

    /// Marks the pairing inactive and drops the delegate handle, so that late
    /// D-Bus pairing events are ignored.
    pub fn cancel(&mut self) {
        self.is_active = false;
        self.pairing_delegate = None;
        self.pairing_expectation = PairingExpectation::None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_pairing_is_active_and_expects_nothing() {
        let pairing = BluetoothPairingFloss::new(Some(7u32));
        assert!(pairing.active());
        assert_eq!(pairing.pairing_expectation(), PairingExpectation::None);
        assert_eq!(pairing.pairing_delegate(), Some(&7));
    }

    #[test]
    fn new_pairing_with_null_delegate_keeps_none() {
        let pairing: BluetoothPairingFloss<u32> = BluetoothPairingFloss::new(None);
        assert!(pairing.pairing_delegate().is_none());
    }

    #[test]
    fn set_active_and_expectation_are_stored() {
        let mut pairing = BluetoothPairingFloss::new(Some(1u32));
        pairing.set_active(false);
        pairing.set_pairing_expectation(PairingExpectation::Passkey);
        assert!(!pairing.active());
        assert_eq!(pairing.pairing_expectation(), PairingExpectation::Passkey);
        assert_eq!(pairing.pairing_delegate(), Some(&1));
    }

    #[test]
    fn cancel_deactivates_clears_delegate_and_expectation() {
        let mut pairing = BluetoothPairingFloss::new(Some(1u32));
        pairing.set_pairing_expectation(PairingExpectation::Confirmation);
        pairing.cancel();
        assert!(!pairing.active());
        assert!(pairing.pairing_delegate().is_none());
        assert_eq!(pairing.pairing_expectation(), PairingExpectation::None);
    }
}
