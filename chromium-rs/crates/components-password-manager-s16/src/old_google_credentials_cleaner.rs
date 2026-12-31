// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/old_google_credentials_cleaner.h`
//! and `.cc`.
//!
//! The C++ `raw_ptr` observer is a [`Weak`] pointer here, and the consumer is
//! held by the store as a `Weak` pointer, so [`OldGoogleCredentialCleaner::new`]
//! returns an `Rc`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::time::Time;
use components_password_manager_s1::browser::password_store::password_store_backend_error::PasswordStoreBackendError;
use components_password_manager_s1::common::password_manager_pref_names::WERE_OLD_GOOGLE_LOGINS_REMOVED;
use components_password_manager_s4::browser::password_form::Scheme;
use components_password_manager_s4::browser::password_store::password_store_consumer::PasswordStoreConsumer;
use components_password_manager_s4::browser::password_store::password_store_interface::PasswordStoreInterface;
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use components_prefs_s2::pref_service::PrefService;
use google_apis_common_s1::time_util::{from_exploded, Exploded};

use crate::credentials_cleaner::{CredentialsCleaner, CredentialsCleanerObserver};

/// The realms of the Google logins that are removed.
const OLD_GOOGLE_REALMS: [&str; 4] = [
    "http://www.google.com",
    "http://www.google.com/",
    "https://www.google.com",
    "https://www.google.com/",
];

/// Clears all the stored www.google.com passwords that were created before 2012.
pub struct OldGoogleCredentialCleaner {
    weak_self: Weak<OldGoogleCredentialCleaner>,
    /// The clean-up is performed on this store.
    store: Rc<dyn PasswordStoreInterface>,
    /// Records the time when the clean-up was performed. Not owned.
    prefs: Rc<PrefService>,
    /// Receives the completion of the clean-up. Set by `start_cleaning`.
    observer: RefCell<Option<Weak<dyn CredentialsCleanerObserver>>>,
}

impl OldGoogleCredentialCleaner {
    /// The cleaning is made for the credentials of `store`. The preference of
    /// `prefs` records when the cleaning was performed.
    pub fn new(store: Rc<dyn PasswordStoreInterface>, prefs: Rc<PrefService>) -> Rc<Self> {
        Rc::new_cyclic(|weak_self| Self {
            weak_self: weak_self.clone(),
            store,
            prefs,
            observer: RefCell::new(None),
        })
    }

    /// Notifies the observer that the clean-up is completed. Nothing is
    /// notified when the observer is gone.
    fn notify_cleaning_completed(&self) {
        let observer = self.observer.borrow().as_ref().and_then(Weak::upgrade);
        if let Some(observer) = observer {
            observer.cleaning_completed();
        }
    }
}

/// The time before which the Google logins are removed: January 1st, 2012, in
/// UTC. The C++ code leaves the time null when the conversion fails.
fn cutoff() -> Time {
    from_exploded(
        &Exploded {
            year: 2012,
            month: 1,
            day_of_week: 0,
            day_of_month: 1,
            hour: 0,
            minute: 0,
            second: 0,
            millisecond: 0,
        },
        None,
    )
    .unwrap_or_default()
}

/// `IsOldGoogleForm`: an HTML credential of www.google.com that was created
/// before `cutoff`.
fn is_old_google_form(form: &StoredCredential, cutoff: Time) -> bool {
    form.scheme == Scheme::Html
        && OLD_GOOGLE_REALMS.contains(&form.signon_realm.as_str())
        && form.date_created < cutoff
}

impl CredentialsCleaner for OldGoogleCredentialCleaner {
    fn needs_cleaning(&self) -> bool {
        !self.prefs.get_boolean(WERE_OLD_GOOGLE_LOGINS_REMOVED)
    }

    fn start_cleaning(&self, observer: Weak<dyn CredentialsCleanerObserver>) {
        debug_assert!(self.observer.borrow().is_none());
        *self.observer.borrow_mut() = Some(observer);
        let consumer: Weak<dyn PasswordStoreConsumer> = self.weak_self.clone();
        self.store.get_autofillable_logins(consumer);
    }
}

impl PasswordStoreConsumer for OldGoogleCredentialCleaner {
    fn on_get_password_store_results_or_error_from(
        &self,
        _store: &dyn PasswordStoreInterface,
        results_or_error: Result<Vec<StoredCredential>, PasswordStoreBackendError>,
    ) {
        let Ok(results) = results_or_error else {
            self.notify_cleaning_completed();
            return;
        };
        let cutoff = cutoff();
        for form in &results {
            if is_old_google_form(form, cutoff) {
                self.store.remove_login(form);
            }
        }
        self.prefs.set_boolean(WERE_OLD_GOOGLE_LOGINS_REMOVED, true);
        self.notify_cleaning_completed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    use crate::password_store_fake::FakePasswordStore;
    use crate::remote_actor_credential_saving_controller::tests::prefs_support::MemoryPrefStore;
    use chromium_base::value::Value;
    use components_prefs_s1::pref_registry::{
        PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS,
    };
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;

    /// `CredentialsCleaner::Observer` mock: counts the completions.
    #[derive(Default)]
    struct CountingObserver {
        completed: Cell<usize>,
    }

    impl CredentialsCleanerObserver for CountingObserver {
        fn cleaning_completed(&self) {
            self.completed.set(self.completed.get() + 1);
        }
    }

    /// `CreateForm`: an HTML form with the signon realm `signon_realm`.
    fn form(signon_realm: &str) -> StoredCredential {
        StoredCredential {
            scheme: Scheme::Html,
            signon_realm: signon_realm.to_string(),
            ..Default::default()
        }
    }

    /// A preference service with the pref of the clean-up, set to `removed`.
    fn make_prefs(removed: bool) -> Rc<PrefService> {
        let registry = Rc::new(PrefRegistry::new());
        registry.register_preference(
            WERE_OLD_GOOGLE_LOGINS_REMOVED,
            Value::Bool(false),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
        let prefs = factory.create(registry);
        if removed {
            prefs.set_boolean(WERE_OLD_GOOGLE_LOGINS_REMOVED, true);
        }
        prefs
    }

    /// A time of January 1st, 2012, at `second` seconds past midnight, in UTC.
    fn time_in_2012(second: i32) -> Time {
        from_exploded(
            &Exploded {
                year: 2012,
                month: 1,
                day_of_week: 0,
                day_of_month: 1,
                hour: 0,
                minute: 0,
                second,
                millisecond: 0,
            },
            None,
        )
        .expect("a valid date")
    }

    fn start(
        store: &Rc<FakePasswordStore>,
        prefs: &Rc<PrefService>,
        observer: &Rc<CountingObserver>,
    ) -> Rc<OldGoogleCredentialCleaner> {
        let cleaner = OldGoogleCredentialCleaner::new(store.clone(), prefs.clone());
        assert!(cleaner.needs_cleaning());
        let observer_dyn: Rc<dyn CredentialsCleanerObserver> = observer.clone();
        cleaner.start_cleaning(Rc::downgrade(&observer_dyn));
        cleaner
    }

    #[test]
    fn test_old_google_passwords_are_deleted() {
        let prefs = make_prefs(false);
        assert!(!prefs.get_boolean(WERE_OLD_GOOGLE_LOGINS_REMOVED));
        let realms = [
            "http://www.google.com",
            "http://www.google.com/",
            "https://www.google.com",
            "https://www.google.com/",
        ];
        let store = Rc::new(FakePasswordStore::default());
        *store.autofillable.borrow_mut() =
            Some(Ok(realms.iter().map(|realm| form(realm)).collect()));
        let observer = Rc::new(CountingObserver::default());
        let _cleaner = start(&store, &prefs, &observer);
        assert_eq!(*store.removed.borrow(), realms.map(String::from).to_vec());
        assert_eq!(observer.completed.get(), 1);
        assert!(prefs.get_boolean(WERE_OLD_GOOGLE_LOGINS_REMOVED));
    }

    #[test]
    fn test_newer_google_passwords_are_not_deleted() {
        let prefs = make_prefs(false);
        let old_form = form("http://www.google.com");
        // A form created after the cutoff.
        let mut new_form = form("https://www.google.com");
        new_form.date_created = time_in_2012(1);
        let store = Rc::new(FakePasswordStore::default());
        *store.autofillable.borrow_mut() =
            Some(Ok(vec![old_form, new_form, form("http://test.com/")]));
        let observer = Rc::new(CountingObserver::default());
        let _cleaner = start(&store, &prefs, &observer);
        assert_eq!(
            *store.removed.borrow(),
            vec!["http://www.google.com".to_string()]
        );
        assert_eq!(observer.completed.get(), 1);
        assert!(prefs.get_boolean(WERE_OLD_GOOGLE_LOGINS_REMOVED));
    }

    #[test]
    fn test_no_clearing_needed() {
        let prefs = make_prefs(true);
        let store = Rc::new(FakePasswordStore::default());
        let cleaner = OldGoogleCredentialCleaner::new(store, prefs);
        assert!(!cleaner.needs_cleaning());
    }

    #[test]
    fn test_failed_read_completes_without_setting_pref() {
        let prefs = make_prefs(false);
        let store = Rc::new(FakePasswordStore::default());
        *store.autofillable.borrow_mut() = Some(Err(PasswordStoreBackendError::new(
            components_password_manager_s1::browser::password_store::password_store_backend_error::PasswordStoreBackendErrorType::Uncategorized,
        )));
        let observer = Rc::new(CountingObserver::default());
        let _cleaner = start(&store, &prefs, &observer);
        assert!(store.removed.borrow().is_empty());
        assert_eq!(observer.completed.get(), 1);
        assert!(!prefs.get_boolean(WERE_OLD_GOOGLE_LOGINS_REMOVED));
    }
}
