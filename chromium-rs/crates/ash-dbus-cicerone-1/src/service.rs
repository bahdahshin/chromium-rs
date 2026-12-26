// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Service availability events and signal delivery to the observers.

use chromium_base::observers::ObserverList;

use crate::observer::CiceroneObserver;
use crate::spec::CiceroneSpec;

/// Handles a change of the owner of the Cicerone bus name, as
/// `NameOwnerChangedReceived` does.
///
/// An empty `old_owner` means the name had no owner before. An empty
/// `new_owner` means it has none now. If both are set, both events are sent,
/// stop first.
pub fn name_owner_changed<S: CiceroneSpec>(
    observers: &ObserverList<dyn CiceroneObserver<S>>,
    old_owner: &str,
    new_owner: &str,
) {
    if !old_owner.is_empty() {
        observers.notify(|observer| observer.cicerone_service_stopped());
    }
    if !new_owner.is_empty() {
        observers.notify(|observer| observer.cicerone_service_started());
    }
}

/// Passes a parsed signal to the observers. A signal that did not parse is
/// dropped, and no observer is called, as the C++ `On...Signal` handlers do.
pub fn deliver_signal<S: CiceroneSpec, P>(
    observers: &ObserverList<dyn CiceroneObserver<S>>,
    parsed: Option<P>,
    notify: impl Fn(&dyn CiceroneObserver<S>, &P),
) {
    let Some(parsed) = parsed else { return };
    observers.notify(|observer| notify(observer, &parsed));
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_proto::components::reporting::proto::synced::session_affiliated_user::SessionAffiliatedUser;

    use super::*;
    use crate::method::Method;
    use crate::signals::SignalKind;

    /// Test names for the signals. The payload is any generated message.
    struct TestSpec;

    impl CiceroneSpec for TestSpec {
        type ContainerStartedSignal = SessionAffiliatedUser;
        type ContainerShutdownSignal = SessionAffiliatedUser;
        type LxdContainerCreatedSignal = SessionAffiliatedUser;
        type LxdContainerDeletedSignal = SessionAffiliatedUser;
        type LxdContainerDownloadingSignal = SessionAffiliatedUser;
        type TremplinStartedSignal = SessionAffiliatedUser;
        type LxdContainerStartingSignal = SessionAffiliatedUser;
        type ExportLxdContainerProgressSignal = SessionAffiliatedUser;
        type ImportLxdContainerProgressSignal = SessionAffiliatedUser;
        type PendingAppListUpdatesSignal = SessionAffiliatedUser;
        type StartLxdProgressSignal = SessionAffiliatedUser;
        type FileWatchTriggeredSignal = SessionAffiliatedUser;
        type LowDiskSpaceTriggeredSignal = SessionAffiliatedUser;
        type InhibitScreensaverSignal = SessionAffiliatedUser;
        type UninhibitScreensaverSignal = SessionAffiliatedUser;

        fn interface_name() -> &'static str {
            "test.interface"
        }
        fn service_name() -> &'static str {
            "test.service"
        }
        fn service_path() -> &'static str {
            "/test/service"
        }
        fn method_name(_method: Method) -> &'static str {
            "TestMethod"
        }
        fn signal_name(signal: SignalKind) -> &'static str {
            match signal {
                SignalKind::ContainerStarted => "ContainerStarted",
                _ => "OtherSignal",
            }
        }
    }

    #[derive(Default)]
    struct Recorder {
        events: RefCell<Vec<String>>,
    }

    impl CiceroneObserver<TestSpec> for Recorder {
        fn cicerone_service_stopped(&self) {
            self.events.borrow_mut().push("stopped".to_string());
        }
        fn cicerone_service_started(&self) {
            self.events.borrow_mut().push("started".to_string());
        }
        fn on_container_started(&self, signal: &SessionAffiliatedUser) {
            let email = signal.user_email.clone().unwrap_or_default();
            self.events.borrow_mut().push(format!("container:{email}"));
        }
    }

    fn list_of(recorders: &[&Rc<Recorder>]) -> ObserverList<dyn CiceroneObserver<TestSpec>> {
        let list = ObserverList::default();
        for r in recorders {
            let obs: Rc<dyn CiceroneObserver<TestSpec>> = (*r).clone();
            list.add(&obs);
        }
        list
    }

    #[test]
    fn owner_gone_only_sends_stopped() {
        let r = Rc::new(Recorder::default());
        name_owner_changed(&list_of(&[&r]), ":1.5", "");
        assert_eq!(*r.events.borrow(), vec!["stopped"]);
    }

    #[test]
    fn owner_appeared_only_sends_started() {
        let r = Rc::new(Recorder::default());
        name_owner_changed(&list_of(&[&r]), "", ":1.6");
        assert_eq!(*r.events.borrow(), vec!["started"]);
    }

    #[test]
    fn owner_replaced_sends_stopped_then_started() {
        let r = Rc::new(Recorder::default());
        name_owner_changed(&list_of(&[&r]), ":1.5", ":1.6");
        assert_eq!(*r.events.borrow(), vec!["stopped", "started"]);
    }

    #[test]
    fn no_owner_before_or_after_sends_nothing() {
        let r = Rc::new(Recorder::default());
        name_owner_changed(&list_of(&[&r]), "", "");
        assert!(r.events.borrow().is_empty());
    }

    #[test]
    fn every_observer_gets_each_event() {
        let a = Rc::new(Recorder::default());
        let b = Rc::new(Recorder::default());
        name_owner_changed(&list_of(&[&a, &b]), ":1.5", ":1.6");
        assert_eq!(*a.events.borrow(), vec!["stopped", "started"]);
        assert_eq!(*b.events.borrow(), vec!["stopped", "started"]);
    }

    #[test]
    fn a_dropped_observer_is_skipped() {
        let a = Rc::new(Recorder::default());
        let list = list_of(&[&a]);
        drop(a);
        name_owner_changed(&list, ":1.5", ":1.6");
        assert!(list.is_empty());
    }

    #[test]
    fn signal_that_did_not_parse_calls_no_observer() {
        let r = Rc::new(Recorder::default());
        deliver_signal::<TestSpec, SessionAffiliatedUser>(&list_of(&[&r]), None, |o, s| {
            o.on_container_started(s)
        });
        assert!(r.events.borrow().is_empty());
    }

    #[test]
    fn parsed_signal_is_passed_to_each_observer() {
        let r = Rc::new(Recorder::default());
        let signal = SessionAffiliatedUser {
            user_email: Some("a@b".to_string()),
            ..Default::default()
        };
        deliver_signal::<TestSpec, SessionAffiliatedUser>(&list_of(&[&r]), Some(signal), |o, s| {
            o.on_container_started(s)
        });
        assert_eq!(*r.events.borrow(), vec!["container:a@b"]);
    }
}
