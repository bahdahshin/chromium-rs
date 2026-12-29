// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/optimization_guide/core/hints/push_notification_manager.h` and
//! `.cc`.
//!
//! `PushNotificationManager::Delegate` and `Observer` are traits. The C++
//! delegate is not owned by the manager, so the manager keeps a `Weak` to it.
//! Observers are kept as `Weak` too, as `base::ObserverList` does.
//!
//! The `DCHECK`s of `OnDelegateReady` (a delegate is set, and push
//! notifications are enabled) are not checked here, as in a release build.
//! `OnNewPushNotification` records the histogram of the received type in the
//! `Histograms` that the caller passes in.

use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::observers::ObserverList;
use chromium_proto::components::optimization_guide::proto::common_types::Any;
use chromium_proto::components::optimization_guide::proto::hints::{
    KeyRepresentation, OptimizationType,
};
use chromium_proto::components::optimization_guide::proto::push_notification::HintNotificationPayload;

/// The histogram of the received notification types.
const RECEIVED_NOTIFICATION_TYPE_HISTOGRAM: &str =
    "OptimizationGuide.PushNotifications.ReceivedNotificationType";

/// `PushNotificationManager::Delegate`: the actions that the manager asks of
/// its owner when a new pushed hint is being processed.
pub trait Delegate {
    /// Removes a batch of hints, typically from a cache, and then runs
    /// `on_success`.
    fn remove_fetched_entries_by_hint_keys(
        &self,
        on_success: Box<dyn FnOnce()>,
        key_representation: KeyRepresentation,
        hint_keys: &BTreeSet<String>,
    );
}

/// `PushNotificationManager::Observer`: processes the payload of a
/// notification. Observers parse the `Any` to a specific proto type.
pub trait Observer {
    /// Processes the `HintNotificationPayload.payload`.
    fn on_notification_payload(&self, optimization_type: OptimizationType, payload: &Any);
}

/// `PushNotificationManager`.
#[derive(Default)]
pub struct PushNotificationManager {
    /// Not owned, as in C++. The owner keeps the delegate alive.
    delegate: Option<Weak<dyn Delegate>>,
    /// Observers that handle the custom payload.
    observers: ObserverList<dyn Observer>,
}

impl PushNotificationManager {
    /// `PushNotificationManager::PushNotificationManager()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `SetDelegate`. Passing `None` clears the delegate.
    pub fn set_delegate(&mut self, delegate: Option<&Rc<dyn Delegate>>) {
        self.delegate = delegate.map(Rc::downgrade);
    }

    /// `OnDelegateReady`. The C++ DCHECKs are not checked here.
    pub fn on_delegate_ready(&self) {}

    /// `OnNewPushNotification`: a notification that has a hint key and a key
    /// representation is dispatched to the observers.
    pub fn on_new_push_notification(
        &self,
        notification: &HintNotificationPayload,
        histograms: &Histograms,
    ) {
        if notification.hint_key.is_none() {
            return;
        }
        if notification.key_representation.is_none() {
            return;
        }
        self.dispatch_payload(notification, histograms);
    }

    /// `AddObserver`.
    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.remove(observer);
    }

    /// `DispatchPayload`: records the type, notifies the observers, and then
    /// removes the fetched entries of the hint key.
    fn dispatch_payload(&self, notification: &HintNotificationPayload, histograms: &Histograms) {
        // No custom payload or optimization type.
        let (Some(payload), Some(optimization_type)) =
            (&notification.payload, notification.optimization_type)
        else {
            return;
        };

        histograms.record(
            RECEIVED_NOTIFICATION_TYPE_HISTOGRAM,
            i64::from(optimization_type.0),
        );

        self.observers.notify(|observer| {
            observer.on_notification_payload(optimization_type, payload);
        });

        let Some(delegate) = self.delegate.as_ref().and_then(Weak::upgrade) else {
            // Without a delegate there is no store to update.
            return;
        };
        let hint_keys = BTreeSet::from([notification.hint_key.clone().unwrap_or_default()]);
        delegate.remove_fetched_entries_by_hint_keys(
            Box::new(|| {}),
            notification.key_representation(),
            &hint_keys,
        );
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use chromium_proto::components::optimization_guide::proto::common_types::Any;

    use super::*;

    #[derive(Default)]
    struct TestDelegate {
        removed_entries: RefCell<Vec<(KeyRepresentation, BTreeSet<String>)>>,
    }

    impl Delegate for TestDelegate {
        fn remove_fetched_entries_by_hint_keys(
            &self,
            on_success: Box<dyn FnOnce()>,
            key_representation: KeyRepresentation,
            hint_keys: &BTreeSet<String>,
        ) {
            self.removed_entries
                .borrow_mut()
                .push((key_representation, hint_keys.clone()));
            on_success();
        }
    }

    /// The mock of the C++ `MockObserver`: it saves the payloads it is given.
    #[derive(Default)]
    struct MockObserver {
        calls: RefCell<Vec<(OptimizationType, Any)>>,
    }

    impl Observer for MockObserver {
        fn on_notification_payload(&self, optimization_type: OptimizationType, payload: &Any) {
            self.calls
                .borrow_mut()
                .push((optimization_type, payload.clone()));
        }
    }

    #[derive(Default)]
    struct AnotherMockObserver;

    impl Observer for AnotherMockObserver {
        fn on_notification_payload(&self, _: OptimizationType, _: &Any) {}
    }

    struct Fixture {
        manager: PushNotificationManager,
        observer: Rc<MockObserver>,
        delegate: Rc<TestDelegate>,
    }

    impl Fixture {
        /// `PushNotificationManagerUnitTest::SetUp`.
        fn new() -> Self {
            let delegate = Rc::new(TestDelegate::default());
            let observer = Rc::new(MockObserver::default());
            let mut manager = PushNotificationManager::new();
            let delegate_dyn: Rc<dyn Delegate> = delegate.clone();
            manager.set_delegate(Some(&delegate_dyn));
            let observer_dyn: Rc<dyn Observer> = observer.clone();
            manager.add_observer(&observer_dyn);
            Self {
                manager,
                observer,
                delegate,
            }
        }
    }

    #[test]
    fn test_new_notification_received() {
        let f = Fixture::new();
        let histograms = Histograms::default();
        let notification = HintNotificationPayload {
            hint_key: Some("hintkey".to_string()),
            key_representation: Some(KeyRepresentation::HOST),
            optimization_type: Some(OptimizationType::PERFORMANCE_HINTS),
            payload: Some(Any {
                type_url: Some("type_url".to_string()),
                value: Some(b"value".to_vec()),
                ..Default::default()
            }),
            ..Default::default()
        };

        f.manager
            .on_new_push_notification(&notification, &histograms);

        assert_eq!(
            histograms.samples(RECEIVED_NOTIFICATION_TYPE_HISTOGRAM),
            vec![i64::from(OptimizationType::PERFORMANCE_HINTS.0)]
        );
        let calls = f.observer.calls.borrow();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, OptimizationType::PERFORMANCE_HINTS);
        assert_eq!(calls[0].1.type_url.as_deref(), Some("type_url"));
        assert_eq!(calls[0].1.value.as_deref(), Some(b"value".as_slice()));

        let removed = f.delegate.removed_entries.borrow();
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0].0, KeyRepresentation::HOST);
        assert_eq!(removed[0].1, BTreeSet::from(["hintkey".to_string()]));
    }

    #[test]
    fn test_new_notification_received_no_payload() {
        let f = Fixture::new();
        let histograms = Histograms::default();
        let notification = HintNotificationPayload {
            hint_key: Some("hintkey".to_string()),
            key_representation: Some(KeyRepresentation::HOST),
            optimization_type: Some(OptimizationType::PERFORMANCE_HINTS),
            ..Default::default()
        };

        f.manager
            .on_new_push_notification(&notification, &histograms);

        assert!(histograms
            .samples(RECEIVED_NOTIFICATION_TYPE_HISTOGRAM)
            .is_empty());
        assert!(f.observer.calls.borrow().is_empty());
        assert!(f.delegate.removed_entries.borrow().is_empty());
    }

    #[test]
    fn test_add_remove_observer() {
        let f = Fixture::new();
        let another: Rc<dyn Observer> = Rc::new(AnotherMockObserver);
        f.manager.add_observer(&another);
        assert!(f.manager.observers.has(&another));
        f.manager.remove_observer(&another);
        assert!(!f.manager.observers.has(&another));
    }
}
