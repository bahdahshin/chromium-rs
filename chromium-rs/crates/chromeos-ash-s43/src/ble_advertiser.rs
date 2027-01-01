// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/ble_advertiser.{h,cc}`.
//!
//! The C++ class is a base class with a raw, non-owning pointer to its
//! delegate. The port keeps the delegate as a `Weak` reference: a delegate that
//! has been dropped receives no more notifications.

use std::rc::Weak;

use crate::connection_priority::ConnectionPriority;
use crate::device_id_pair::DeviceIdPair;

/// `BleAdvertiser::Delegate`.
pub trait BleAdvertiserDelegate {
    /// Called when a timeslot ends. `replaced_by_higher_priority_advertisement`
    /// is true when a higher-priority request took the spot, and false when the
    /// timeslot ended on a timeout.
    fn on_advertising_slot_ended(
        &self,
        device_id_pair: &DeviceIdPair,
        replaced_by_higher_priority_advertisement: bool,
    );

    /// Called when no advertisement can be generated for `device_id_pair`.
    fn on_failure_to_generate_advertisement(&self, device_id_pair: &DeviceIdPair);
}

/// `BleAdvertiser`: the requests for BLE advertisements.
pub trait BleAdvertiser {
    /// Adds a request to advertise `request` at `connection_priority`. The
    /// request may be queued. If no advertisement can be generated, the
    /// delegate's `on_failure_to_generate_advertisement` is called.
    fn add_advertisement_request(
        &mut self,
        request: &DeviceIdPair,
        connection_priority: ConnectionPriority,
    );

    /// Updates the priority of a current advertisement.
    fn update_advertisement_request_priority(
        &mut self,
        request: &DeviceIdPair,
        connection_priority: ConnectionPriority,
    );

    /// Removes the request for `request`.
    fn remove_advertisement_request(&mut self, request: &DeviceIdPair);
}

/// The part of `BleAdvertiser` that implementations share: the delegate and the
/// two `Notify*` functions.
#[derive(Debug)]
pub struct BleAdvertiserBase {
    delegate: Weak<dyn BleAdvertiserDelegate>,
}

impl BleAdvertiserBase {
    /// `BleAdvertiser(Delegate* delegate)`.
    pub fn new(delegate: Weak<dyn BleAdvertiserDelegate>) -> Self {
        Self { delegate }
    }

    /// `NotifyAdvertisingSlotEnded`.
    pub fn notify_advertising_slot_ended(
        &self,
        device_id_pair: &DeviceIdPair,
        replaced_by_higher_priority_advertisement: bool,
    ) {
        if let Some(delegate) = self.delegate.upgrade() {
            delegate.on_advertising_slot_ended(
                device_id_pair,
                replaced_by_higher_priority_advertisement,
            );
        }
    }

    /// `NotifyFailureToGenerateAdvertisement`.
    pub fn notify_failure_to_generate_advertisement(&self, device_id_pair: &DeviceIdPair) {
        if let Some(delegate) = self.delegate.upgrade() {
            delegate.on_failure_to_generate_advertisement(device_id_pair);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    #[derive(Default)]
    struct FakeDelegate {
        slot_ended: RefCell<Vec<(DeviceIdPair, bool)>>,
        failures: RefCell<Vec<DeviceIdPair>>,
    }

    impl BleAdvertiserDelegate for FakeDelegate {
        fn on_advertising_slot_ended(
            &self,
            device_id_pair: &DeviceIdPair,
            replaced_by_higher_priority_advertisement: bool,
        ) {
            self.slot_ended.borrow_mut().push((
                device_id_pair.clone(),
                replaced_by_higher_priority_advertisement,
            ));
        }

        fn on_failure_to_generate_advertisement(&self, device_id_pair: &DeviceIdPair) {
            self.failures.borrow_mut().push(device_id_pair.clone());
        }
    }

    #[test]
    fn notifications_reach_the_delegate() {
        let delegate = Rc::new(FakeDelegate::default());
        let weak: Weak<dyn BleAdvertiserDelegate> = Rc::downgrade(&delegate) as _;
        let base = BleAdvertiserBase::new(weak);
        let pair = DeviceIdPair::new("remote", "local");

        base.notify_advertising_slot_ended(&pair, true);
        base.notify_advertising_slot_ended(&pair, false);
        base.notify_failure_to_generate_advertisement(&pair);

        assert_eq!(
            vec![(pair.clone(), true), (pair.clone(), false)],
            *delegate.slot_ended.borrow()
        );
        assert_eq!(vec![pair], *delegate.failures.borrow());
    }

    #[test]
    fn dropped_delegate_receives_nothing() {
        let delegate = Rc::new(FakeDelegate::default());
        let weak: Weak<dyn BleAdvertiserDelegate> = Rc::downgrade(&delegate) as _;
        let base = BleAdvertiserBase::new(weak);
        drop(delegate);
        // No delegate is left, so the call does nothing.
        base.notify_failure_to_generate_advertisement(&DeviceIdPair::new("a", "b"));
    }
}
