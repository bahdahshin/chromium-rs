// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/smart_card/smart_card_reader_tracker.{h,cc}`.
//!
//! The tracker keeps the list of smart card readers and their states, and
//! tells its observers about changes. The C++ class is an interface (`Start` and
//! `Stop` are pure virtual), so here it is the trait [`SmartCardReaderTracker`].
//! The `KeyedService` base of the C++ is the owner's business and is not ported.
//! Observers are kept as `Rc` references, so the observer list does not own them.

use std::rc::Rc;

use chromium_base::observers::ObserverList;

/// `SmartCardReaderTracker::ReaderInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReaderInfo {
    pub name: String,
    // A subset of `device::mojom::SmartCardReaderStateFlags`.
    pub unavailable: bool,
    pub empty: bool,
    pub present: bool,
    pub exclusive: bool,
    pub inuse: bool,
    pub mute: bool,
    pub unpowered: bool,
    /// Number of card insertion and removal events that happened in this reader.
    /// Always zero where the platform does not support it.
    pub event_count: u16,
    pub answer_to_reset: Vec<u8>,
}

/// `SmartCardReaderTracker::Observer`. The methods that are not overridden do
/// nothing, as in C++.
///
/// Note that there is no `on_reader_added`: the browser code does not need it,
/// and the PC/SC feature it would need is missing on macOS.
pub trait Observer {
    /// Called when a smart card reader is removed from the system.
    fn on_reader_removed(&self, _reader_name: &str) {}

    /// Called when the attributes (state and or ATR) of a smart card reader change.
    fn on_reader_changed(&self, _reader_info: &ReaderInfo) {}

    /// Called when an error that prevents the monitoring of reader changes
    /// occurs. It can be retried with a new `start` call.
    fn on_error(&self, _error: SmartCardError) {}
}

/// `SmartCardReaderTracker::ObserverList`: the observers, without duplicates.
#[derive(Default)]
pub struct ReaderObserverList {
    observers: ObserverList<dyn Observer>,
}

impl ReaderObserverList {
    pub fn empty(&self) -> bool {
        self.observers.is_empty()
    }

    /// Adds `observer`, unless it is already in the list.
    pub fn add_observer_if_missing(&self, observer: &Rc<dyn Observer>) {
        if !self.observers.has(observer) {
            self.observers.add(observer);
        }
    }

    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.remove(observer);
    }

    pub fn notify_reader_changed(&self, reader_info: &ReaderInfo) {
        self.observers
            .notify(|observer| observer.on_reader_changed(reader_info));
    }

    pub fn notify_reader_removed(&self, reader_name: &str) {
        self.observers
            .notify(|observer| observer.on_reader_removed(reader_name));
    }

    pub fn notify_error(&self, error: SmartCardError) {
        self.observers.notify(|observer| observer.on_error(error));
    }
}

/// `SmartCardReaderTracker::StartCallback`. The parameter is the list of the
/// readers that are available. It is `None` if a PC/SC error occurred. If the list
/// is empty, tracking has stopped, as there are no readers to track.
pub type StartCallback = Box<dyn FnOnce(Option<Vec<ReaderInfo>>)>;

/// Keeps track of the current list of readers and their states, and notifies
/// the observers about changes.
pub trait SmartCardReaderTracker {
    /// Returns the list of the currently available smart card readers, and
    /// (re)starts tracking them for changes or removals. It stops tracking once
    /// there are no more observers, at the first error, or when there are no
    /// readers in the system.
    fn start(&self, observer: &Rc<dyn Observer>, callback: StartCallback);

    /// Removes an observer. Stops tracking smart card reader changes, additions
    /// and removals if no other observers are left.
    fn stop(&self, observer: &Rc<dyn Observer>);
}

/// `device::mojom::SmartCardError` of `services/device/public/mojom/smart_card.mojom`,
/// in the order of the mojom file, which gives the values 0 to 31.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SmartCardError {
    RemovedCard,
    ResetCard,
    UnpoweredCard,
    UnresponsiveCard,
    UnsupportedCard,
    ReaderUnavailable,
    SharingViolation,
    NotTransacted,
    NoSmartcard,
    ProtoMismatch,
    SystemCancelled,
    NotReady,
    Cancelled,
    InsufficientBuffer,
    InvalidHandle,
    InvalidParameter,
    InvalidValue,
    NoMemory,
    Timeout,
    UnknownReader,
    UnsupportedFeature,
    NoReadersAvailable,
    ServiceStopped,
    NoService,
    CommError,
    InternalError,
    UnknownCard,
    ServerTooBusy,
    Unexpected,
    Shutdown,
    Unknown,
    PermissionDenied,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Recorder {
        events: RefCell<Vec<String>>,
    }

    impl Observer for Recorder {
        fn on_reader_removed(&self, reader_name: &str) {
            self.events
                .borrow_mut()
                .push(format!("removed {reader_name}"));
        }
        fn on_reader_changed(&self, reader_info: &ReaderInfo) {
            self.events
                .borrow_mut()
                .push(format!("changed {}", reader_info.name));
        }
        fn on_error(&self, error: SmartCardError) {
            self.events.borrow_mut().push(format!("error {error:?}"));
        }
    }

    /// An observer that does not override any method.
    struct Silent;
    impl Observer for Silent {}

    #[test]
    fn reader_info_defaults_to_no_flags() {
        let info = ReaderInfo::default();
        assert!(info.name.is_empty());
        assert!(!info.unavailable && !info.empty && !info.present);
        assert!(!info.exclusive && !info.inuse && !info.mute && !info.unpowered);
        assert_eq!(0, info.event_count);
        assert!(info.answer_to_reset.is_empty());
        assert_eq!(info.clone(), info);
    }

    #[test]
    fn observers_are_added_once_and_notified_in_order() {
        let list = ReaderObserverList::default();
        assert!(list.empty());
        let recorder = Rc::new(Recorder::default());
        let as_observer: Rc<dyn Observer> = recorder.clone();
        list.add_observer_if_missing(&as_observer);
        list.add_observer_if_missing(&as_observer);

        let info = ReaderInfo {
            name: "reader".to_owned(),
            ..ReaderInfo::default()
        };
        list.notify_reader_changed(&info);
        list.notify_reader_removed("reader");
        list.notify_error(SmartCardError::RemovedCard);
        assert_eq!(
            vec!["changed reader", "removed reader", "error RemovedCard"],
            *recorder.events.borrow()
        );

        list.remove_observer(&as_observer);
        assert!(list.empty());
        list.notify_error(SmartCardError::ResetCard);
        assert_eq!(3, recorder.events.borrow().len());
    }

    #[test]
    fn default_methods_do_nothing() {
        let list = ReaderObserverList::default();
        let silent: Rc<dyn Observer> = Rc::new(Silent);
        list.add_observer_if_missing(&silent);
        list.notify_reader_changed(&ReaderInfo::default());
        list.notify_reader_removed("reader");
        list.notify_error(SmartCardError::NoMemory);
        assert!(!list.empty());
    }

    #[test]
    fn smart_card_error_values_follow_the_mojom_order() {
        assert_eq!(0, SmartCardError::RemovedCard as i32);
        assert_eq!(5, SmartCardError::ReaderUnavailable as i32);
        assert_eq!(31, SmartCardError::PermissionDenied as i32);
    }
}
