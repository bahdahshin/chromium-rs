// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/nearby_sharing/contacts/nearby_share_contact_manager.{h,cc}`.
//!
//! The contacts manager talks to the Nearby Share server:
//!
//! 1. The user's contacts are downloaded from People API, through the Nearby
//!    server as a proxy.
//! 2. All of the user's contacts are uploaded to the Nearby server, with the
//!    contacts that are allowed for the selected-contacts visibility mode. The
//!    server then distributes the visibility certificates.
//!
//! Contact data and update notifications go to observers. Nothing is returned
//! from the calls.
//!
//! The C++ class is abstract: its subclass provides `OnStart`, `OnStop`,
//! `DownloadContacts`, the set form of `SetAllowedContacts`,
//! `GetAllowedContacts` and `Bind`. In Rust these are required methods of
//! [`NearbyShareContactManager`], and the rest of the class is default methods
//! that use [`ContactManagerState`].
//!
//! The mojo interface `nearby_share::mojom::ContactManager` is the trait
//! `ContactManager` of `nearby_share_settings`. Its methods are the ones of
//! this trait: `download_contacts` and `set_allowed_contacts`.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_mojom::bindings::PendingReceiver;
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::nearby_share_settings::ContactManager;

use crate::nearby_share_protos::ContactRecord;

/// `NearbyShareContactManager::Observer`.
pub trait NearbyShareContactManagerObserver {
    /// Called with the downloaded contacts, the allowed contact IDs, and the
    /// number of contacts that were filtered out as unreachable.
    fn on_contacts_downloaded(
        &self,
        allowed_contact_ids: &BTreeSet<String>,
        contacts: &[ContactRecord],
        num_unreachable_contacts_filtered_out: u32,
    );

    /// Called after an upload. `did_contacts_change_since_last_upload` tells
    /// whether the contacts changed since the last upload.
    fn on_contacts_uploaded(&self, did_contacts_change_since_last_upload: bool);
}

/// The members of `NearbyShareContactManager` that the base class owns.
pub struct ContactManagerState {
    is_running: Cell<bool>,
    observers: ObserverList<dyn NearbyShareContactManagerObserver>,
}

impl Default for ContactManagerState {
    fn default() -> Self {
        ContactManagerState {
            is_running: Cell::new(false),
            observers: ObserverList::default(),
        }
    }
}

/// `NearbyShareContactManager`.
pub trait NearbyShareContactManager {
    /// The base-class state of the manager.
    fn state(&self) -> &ContactManagerState;

    /// `OnStart()`: called by [`start`](Self::start) when the manager starts.
    fn on_start(&self);

    /// `OnStop()`: called by [`stop`](Self::stop) when the manager stops.
    fn on_stop(&self);

    /// `DownloadContacts()`, the mojo method. Downloads the contacts from the
    /// server, reconciles the allowed contacts with them, and requests an
    /// upload when the contacts or the allowlist changed since the last upload.
    /// Results go to the observers.
    fn download_contacts(&self);

    /// `SetAllowedContacts(const std::set<std::string>&)`: the contacts that
    /// receive the device's selected-contacts visibility certificates.
    /// Changes trigger an upload of the allowlist.
    fn set_allowed_contact_ids(&self, allowed_contact_ids: BTreeSet<String>);

    /// `GetAllowedContacts()`.
    fn get_allowed_contacts(&self) -> BTreeSet<String>;

    /// `Bind()`: binds the mojo receiver of the `ContactManager` interface.
    fn bind(&self, receiver: PendingReceiver<dyn ContactManager>);

    /// `AddObserver()`.
    fn add_observer(&self, observer: &Rc<dyn NearbyShareContactManagerObserver>) {
        self.state().observers.add(observer);
    }

    /// `RemoveObserver()`.
    fn remove_observer(&self, observer: &Rc<dyn NearbyShareContactManagerObserver>) {
        self.state().observers.remove(observer);
    }

    /// `is_running()`.
    fn is_running(&self) -> bool {
        self.state().is_running.get()
    }

    /// `Start()`: does nothing if the manager is already running.
    fn start(&self) {
        if self.is_running() {
            return;
        }
        self.state().is_running.set(true);
        self.on_start();
    }

    /// `Stop()`: does nothing if the manager is not running.
    fn stop(&self) {
        if !self.is_running() {
            return;
        }
        self.state().is_running.set(false);
        self.on_stop();
    }

    /// The mojo form of `SetAllowedContacts`. Mojo has no sets, so the list is
    /// converted to a set.
    fn set_allowed_contacts(&self, allowed_contacts: Vec<String>) {
        let set: BTreeSet<String> = allowed_contacts.into_iter().collect();
        self.set_allowed_contact_ids(set);
    }

    /// `NotifyContactsDownloaded()`.
    fn notify_contacts_downloaded(
        &self,
        allowed_contact_ids: &BTreeSet<String>,
        contacts: &[ContactRecord],
        num_unreachable_contacts_filtered_out: u32,
    ) {
        self.state().observers.notify(|observer| {
            observer.on_contacts_downloaded(
                allowed_contact_ids,
                contacts,
                num_unreachable_contacts_filtered_out,
            );
        });
    }

    /// `NotifyContactsUploaded()`.
    fn notify_contacts_uploaded(&self, did_contacts_change_since_last_upload: bool) {
        self.state().observers.notify(|observer| {
            observer.on_contacts_uploaded(did_contacts_change_since_last_upload);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Recorder {
        starts: Cell<u32>,
        stops: Cell<u32>,
        downloaded: Cell<u32>,
        uploaded: Cell<u32>,
        last_allowed: std::cell::RefCell<BTreeSet<String>>,
    }

    struct Manager {
        state: ContactManagerState,
        allowed: std::cell::RefCell<BTreeSet<String>>,
        recorder: Rc<Recorder>,
    }

    impl NearbyShareContactManager for Manager {
        fn state(&self) -> &ContactManagerState {
            &self.state
        }
        fn on_start(&self) {
            self.recorder.starts.set(self.recorder.starts.get() + 1);
        }
        fn on_stop(&self) {
            self.recorder.stops.set(self.recorder.stops.get() + 1);
        }
        fn download_contacts(&self) {
            self.notify_contacts_downloaded(&self.allowed.borrow(), &[], 2);
        }
        fn set_allowed_contact_ids(&self, allowed_contact_ids: BTreeSet<String>) {
            *self.allowed.borrow_mut() = allowed_contact_ids;
            self.notify_contacts_uploaded(true);
        }
        fn get_allowed_contacts(&self) -> BTreeSet<String> {
            self.allowed.borrow().clone()
        }
        fn bind(&self, _receiver: PendingReceiver<dyn ContactManager>) {}
    }

    impl NearbyShareContactManagerObserver for Recorder {
        fn on_contacts_downloaded(
            &self,
            allowed_contact_ids: &BTreeSet<String>,
            _contacts: &[ContactRecord],
            num_unreachable_contacts_filtered_out: u32,
        ) {
            self.downloaded.set(self.downloaded.get() + 1);
            *self.last_allowed.borrow_mut() = allowed_contact_ids.clone();
            assert_eq!(num_unreachable_contacts_filtered_out, 2);
        }
        fn on_contacts_uploaded(&self, did_contacts_change_since_last_upload: bool) {
            assert!(did_contacts_change_since_last_upload);
            self.uploaded.set(self.uploaded.get() + 1);
        }
    }

    fn manager() -> (
        Manager,
        Rc<Recorder>,
        Rc<dyn NearbyShareContactManagerObserver>,
    ) {
        let recorder = Rc::new(Recorder::default());
        let observer: Rc<dyn NearbyShareContactManagerObserver> = recorder.clone();
        let manager = Manager {
            state: ContactManagerState::default(),
            allowed: std::cell::RefCell::new(BTreeSet::new()),
            recorder: Rc::clone(&recorder),
        };
        manager.add_observer(&observer);
        (manager, recorder, observer)
    }

    #[test]
    fn start_and_stop_only_change_state_once() {
        let (manager, recorder, _observer) = manager();
        assert!(!manager.is_running());
        manager.start();
        manager.start();
        assert!(manager.is_running());
        assert_eq!(recorder.starts.get(), 1);
        manager.stop();
        manager.stop();
        assert!(!manager.is_running());
        assert_eq!(recorder.stops.get(), 1);
    }

    #[test]
    fn set_allowed_contacts_converts_to_a_set_and_notifies() {
        let (manager, recorder, _observer) = manager();
        manager.set_allowed_contacts(vec!["b".to_owned(), "a".to_owned(), "a".to_owned()]);
        assert_eq!(
            manager.get_allowed_contacts(),
            BTreeSet::from(["a".to_owned(), "b".to_owned()])
        );
        assert_eq!(recorder.uploaded.get(), 1);
    }

    #[test]
    fn download_notifies_observers_and_removed_observers_are_not_called() {
        let (manager, recorder, observer) = manager();
        manager.download_contacts();
        assert_eq!(recorder.downloaded.get(), 1);
        manager.remove_observer(&observer);
        manager.download_contacts();
        assert_eq!(recorder.downloaded.get(), 1);
    }
}
