// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/ml_model/logging/ml_log_router.h`
//! and `.cc`.
//!
//! The C++ `base::ObserverList<MlLogReceiver, true>` is
//! `chromium_base::observers::ObserverList`, which holds the receivers weakly.
//! The receivers are therefore `Rc<dyn MlLogReceiver>`.

use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_mojom::components::autofill::core::browser::ml_model::logging::autofill_ml_internals::MlPredictionLog;
use components_feature_engagement_s1::keyed_service::KeyedService;

/// `MlLogReceiver`: an observer of the prediction logs.
pub trait MlLogReceiver {
    /// Called for each log that the router receives, in the order that the
    /// receivers were added.
    fn process_log(&self, log: &MlPredictionLog);
}

/// `MlLogRouter`: passes each prediction log to every receiver that is added.
#[derive(Default)]
pub struct MlLogRouter {
    receivers: ObserverList<dyn MlLogReceiver>,
}

impl MlLogRouter {
    /// `MlLogRouter()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `ProcessLog(log)`: calls `ProcessLog` of every receiver with `log`.
    pub fn process_log(&self, log: MlPredictionLog) {
        self.receivers.notify(|receiver| receiver.process_log(&log));
    }

    /// `HasReceivers()`.
    pub fn has_receivers(&self) -> bool {
        !self.receivers.is_empty()
    }

    /// `AddObserver(receiver)`.
    pub fn add_observer(&self, receiver: &Rc<dyn MlLogReceiver>) {
        self.receivers.add(receiver);
    }

    /// `RemoveObserver(receiver)`.
    pub fn remove_observer(&self, receiver: &Rc<dyn MlLogReceiver>) {
        self.receivers.remove(receiver);
    }
}

impl KeyedService for MlLogRouter {}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[derive(Default)]
    struct RecordingReceiver {
        signatures: RefCell<Vec<String>>,
    }

    impl MlLogReceiver for RecordingReceiver {
        fn process_log(&self, log: &MlPredictionLog) {
            self.signatures
                .borrow_mut()
                .push(log.form_signature.clone());
        }
    }

    fn log(signature: &str) -> MlPredictionLog {
        MlPredictionLog {
            form_signature: signature.to_owned(),
            ..Default::default()
        }
    }

    #[test]
    fn no_receivers_by_default() {
        let router = MlLogRouter::new();
        assert!(!router.has_receivers());
        router.process_log(log("1"));
    }

    #[test]
    fn logs_reach_every_receiver_in_order() {
        let router = MlLogRouter::new();
        let first = Rc::new(RecordingReceiver::default());
        let second = Rc::new(RecordingReceiver::default());
        let first_dyn: Rc<dyn MlLogReceiver> = first.clone();
        let second_dyn: Rc<dyn MlLogReceiver> = second.clone();
        router.add_observer(&first_dyn);
        router.add_observer(&second_dyn);
        assert!(router.has_receivers());
        router.process_log(log("a"));
        router.process_log(log("b"));
        assert_eq!(*first.signatures.borrow(), ["a", "b"]);
        assert_eq!(*second.signatures.borrow(), ["a", "b"]);
    }

    #[test]
    fn removed_receiver_gets_no_more_logs() {
        let router = MlLogRouter::new();
        let receiver = Rc::new(RecordingReceiver::default());
        let receiver_dyn: Rc<dyn MlLogReceiver> = receiver.clone();
        router.add_observer(&receiver_dyn);
        router.process_log(log("before"));
        router.remove_observer(&receiver_dyn);
        assert!(!router.has_receivers());
        router.process_log(log("after"));
        assert_eq!(*receiver.signatures.borrow(), ["before"]);
    }
}
