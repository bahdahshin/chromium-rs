// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Default pairing delegates. The adapter keeps them in priority order, and the
//! first one is used for pairing requests.

use crate::adapter::BluetoothAdapter;
use crate::platform::Platform;

/// `BluetoothAdapter::PairingDelegatePriority`. The order of the variants is
/// the order of the C++ values, so `High` is greater than `Low`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PairingDelegatePriority {
    Low,
    High,
}

impl<P: Platform> BluetoothAdapter<P> {
    /// `AddPairingDelegate()`. A delegate that is already registered is first
    /// removed, so that its priority can change. The delegate goes after the
    /// ones with the same or a higher priority.
    pub fn add_pairing_delegate(
        &mut self,
        pairing_delegate: P::PairingDelegate,
        priority: PairingDelegatePriority,
    ) {
        // Remove the delegate first, so that a change of priority is allowed.
        self.remove_pairing_delegate(pairing_delegate);

        // Insert before the first delegate with a lower priority, or at the end.
        let position = self
            .pairing_delegates
            .iter()
            .position(|(_, existing)| *existing < priority)
            .unwrap_or(self.pairing_delegates.len());
        self.pairing_delegates
            .insert(position, (pairing_delegate, priority));
    }

    /// `RemovePairingDelegate()`. Does nothing if the delegate is not registered.
    pub fn remove_pairing_delegate(&mut self, pairing_delegate: P::PairingDelegate) {
        let position = self
            .pairing_delegates
            .iter()
            .position(|(delegate, _)| *delegate == pairing_delegate);
        if let Some(position) = position {
            self.platform
                .remove_pairing_delegate_internal(pairing_delegate);
            self.pairing_delegates.remove(position);
        }
    }

    /// `DefaultPairingDelegate()`: the first delegate in priority order, or `None`
    /// when there is none.
    pub fn default_pairing_delegate(&self) -> Option<P::PairingDelegate> {
        self.pairing_delegates
            .first()
            .map(|(delegate, _)| *delegate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::harness;

    #[test]
    fn no_default_pairing_delegate() {
        // NoDefaultPairingDelegate.
        let h = harness();
        assert_eq!(h.adapter.default_pairing_delegate(), None);
    }

    #[test]
    fn one_default_pairing_delegate() {
        // OneDefaultPairingDelegate.
        let mut h = harness();
        h.adapter
            .add_pairing_delegate(1, PairingDelegatePriority::Low);
        assert_eq!(h.adapter.default_pairing_delegate(), Some(1));
    }

    #[test]
    fn same_priority_delegates() {
        // SamePriorityDelegates: the first registered is the default, until it is
        // removed.
        let mut h = harness();
        h.adapter
            .add_pairing_delegate(1, PairingDelegatePriority::Low);
        h.adapter
            .add_pairing_delegate(2, PairingDelegatePriority::Low);
        assert_eq!(h.adapter.default_pairing_delegate(), Some(1));

        h.adapter.remove_pairing_delegate(1);
        assert_eq!(h.adapter.default_pairing_delegate(), Some(2));
    }

    #[test]
    fn highest_priority_delegate() {
        // HighestPriorityDelegate.
        let mut h = harness();
        h.adapter
            .add_pairing_delegate(1, PairingDelegatePriority::Low);
        h.adapter
            .add_pairing_delegate(2, PairingDelegatePriority::High);
        assert_eq!(h.adapter.default_pairing_delegate(), Some(2));
    }

    #[test]
    fn unregister_delegate() {
        // UnregisterDelegate. The platform is told before the delegate goes.
        let mut h = harness();
        h.adapter
            .add_pairing_delegate(1, PairingDelegatePriority::Low);
        h.adapter.remove_pairing_delegate(1);
        assert_eq!(h.adapter.default_pairing_delegate(), None);
        assert_eq!(*h.adapter.platform().removed_delegates.borrow(), vec![1]);
    }

    #[test]
    fn removing_an_unknown_delegate_does_nothing() {
        let mut h = harness();
        h.adapter
            .add_pairing_delegate(1, PairingDelegatePriority::Low);
        h.adapter.remove_pairing_delegate(9);
        assert_eq!(h.adapter.default_pairing_delegate(), Some(1));
        assert!(h.adapter.platform().removed_delegates.borrow().is_empty());
    }

    #[test]
    fn priority_order_and_readding_changes_priority() {
        // Low delegates keep their order. A High delegate goes first, and a delegate
        // that is added again moves to its new place.
        let mut h = harness();
        let a = &mut h.adapter;
        a.add_pairing_delegate(1, PairingDelegatePriority::Low);
        a.add_pairing_delegate(2, PairingDelegatePriority::Low);
        a.add_pairing_delegate(3, PairingDelegatePriority::High);
        a.add_pairing_delegate(4, PairingDelegatePriority::High);
        assert_eq!(a.default_pairing_delegate(), Some(3));
        a.remove_pairing_delegate(3);
        assert_eq!(a.default_pairing_delegate(), Some(4));
        a.remove_pairing_delegate(4);
        assert_eq!(a.default_pairing_delegate(), Some(1));

        // Adding 2 again as High moves it to the front. It is removed from its old
        // place first, which tells the platform once.
        a.add_pairing_delegate(2, PairingDelegatePriority::High);
        assert_eq!(a.default_pairing_delegate(), Some(2));
        assert_eq!(*a.platform().removed_delegates.borrow(), vec![3, 4, 2]);
    }
}
