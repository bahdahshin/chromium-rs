// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/language/core/browser/grammatical_gender_service.{h,cc}`.
//!
//! `GrammaticalGenderService` determines the grammatical gender with which the
//! user is addressed, from the capabilities of the primary account. The C++
//! class observes `signin::IdentityManager`, which is not ported in a crate. It
//! is the trait [`IdentityManager`], with the calls that the service makes, and
//! the service receives its events through [`IdentityManagerObserver`].
//!
//! The service is shared as `Rc`, and its state is in `RefCell`s, because the
//! identity manager calls it back while the owner holds it. Observers are kept
//! as `Weak` references: an observer is not kept alive by the service.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use components_signin_s1::tribool::Tribool;
use components_viz_s3::language_experiments::GRAMMATICAL_GENDER_LOCALIZATION;
use ui_base_s2::resource_bundle::Gender;

/// The capabilities of an account that decide the gender. Each one is
/// [`Tribool::Unknown`] until the account's capabilities are fetched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GenderCapabilities {
    /// `should_be_addressed_in_feminine_grammatical_gender`.
    pub feminine: Tribool,
    /// `should_be_addressed_in_masculine_grammatical_gender`.
    pub masculine: Tribool,
    /// `should_be_addressed_in_neuter_grammatical_gender`.
    pub neuter: Tribool,
}

impl Default for GenderCapabilities {
    fn default() -> Self {
        Self {
            feminine: Tribool::Unknown,
            masculine: Tribool::Unknown,
            neuter: Tribool::Unknown,
        }
    }
}

/// The events of `signin::IdentityManager::Observer` that the service handles.
pub trait IdentityManagerObserver {
    /// `OnPrimaryAccountChanged`.
    fn on_primary_account_changed(&self);
    /// `OnExtendedAccountInfoUpdated`, with the id of the account that changed.
    fn on_extended_account_info_updated(&self, account_id: &str);
    /// `OnIdentityManagerShutdown`.
    fn on_identity_manager_shutdown(&self);
}

/// The calls that the service makes to `signin::IdentityManager`.
pub trait IdentityManager {
    /// `GetPrimaryAccountId(ConsentLevel::kSignin)`: `None` when signed out.
    fn primary_account_id(&self) -> Option<String>;
    /// The capabilities of the account from `FindExtendedAccountInfo`. `None`
    /// if the account has no extended account info, which means that its
    /// capabilities are unknown.
    fn account_capabilities(&self, account_id: &str) -> Option<GenderCapabilities>;
    /// Adds an observer. The identity manager keeps it weakly.
    fn add_observer(&self, observer: Weak<dyn IdentityManagerObserver>);
}

/// `GrammaticalGenderService::Observer`.
pub trait GrammaticalGenderObserver {
    /// Called whenever the determined gender changes.
    fn on_grammatical_gender_changed(&self, gender: Gender);
    /// Called when the service is shutting down. Observers must stop observing
    /// the service.
    fn on_grammatical_gender_service_shutdown(&self);
}

/// Observes the identity manager on behalf of the service. It holds the service
/// weakly, so that the service can be released.
struct ServiceIdentityObserver {
    service: Weak<GrammaticalGenderService>,
}

impl IdentityManagerObserver for ServiceIdentityObserver {
    fn on_primary_account_changed(&self) {
        if let Some(service) = self.service.upgrade() {
            service.update_grammatical_gender();
        }
    }

    fn on_extended_account_info_updated(&self, account_id: &str) {
        if let Some(service) = self.service.upgrade() {
            service.on_extended_account_info_updated(account_id);
        }
    }

    fn on_identity_manager_shutdown(&self) {
        if let Some(service) = self.service.upgrade() {
            service.on_identity_manager_shutdown();
        }
    }
}

/// Determines the grammatical gender with which the user should be addressed.
///
/// The gender is taken from the account only if `GrammaticalGenderLocalization`
/// is enabled, and is `Gender::Other` otherwise.
pub struct GrammaticalGenderService {
    /// Whether the feature was enabled when the service was created.
    feature_enabled: bool,
    /// The identity manager. It is released by [`GrammaticalGenderService::shutdown`]
    /// and by [`GrammaticalGenderService::on_identity_manager_shutdown`].
    identity_manager: RefCell<Option<Rc<dyn IdentityManager>>>,
    /// The identity observation. Dropping it stops observing.
    identity_observation: RefCell<Option<Rc<ServiceIdentityObserver>>>,
    gender: RefCell<Option<Gender>>,
    observers: RefCell<Vec<Weak<dyn GrammaticalGenderObserver>>>,
}

impl GrammaticalGenderService {
    /// Creates the service and determines the gender. The observers are not
    /// notified of this first gender. The feature state is read here, once.
    pub fn new(identity_manager: Rc<dyn IdentityManager>, features: &FeatureList) -> Rc<Self> {
        let feature_enabled = features.is_enabled(&GRAMMATICAL_GENDER_LOCALIZATION);
        let service = Rc::new(Self {
            feature_enabled,
            identity_manager: RefCell::new(Some(Rc::clone(&identity_manager))),
            identity_observation: RefCell::new(None),
            gender: RefCell::new(None),
            observers: RefCell::new(Vec::new()),
        });
        // The gender can only change if the feature is enabled.
        if feature_enabled {
            let observer = Rc::new(ServiceIdentityObserver {
                service: Rc::downgrade(&service),
            });
            let weak: Weak<dyn IdentityManagerObserver> = Rc::downgrade(&observer) as _;
            identity_manager.add_observer(weak);
            *service.identity_observation.borrow_mut() = Some(observer);
        }
        service.update_grammatical_gender();
        service
    }

    /// The gender with which the user should be addressed. It is the last known
    /// gender if the current one cannot be determined yet, and `None` if there
    /// is no last known gender. `Gender::Other` means that the user has no known
    /// grammatical gender preference.
    pub fn get_grammatical_gender(&self) -> Option<Gender> {
        *self.gender.borrow()
    }

    /// Adds an observer. It is notified of the changes after this call.
    pub fn add_observer(&self, observer: &Rc<dyn GrammaticalGenderObserver>) {
        self.observers.borrow_mut().push(Rc::downgrade(observer));
    }

    /// Removes an observer that was added with [`Self::add_observer`].
    pub fn remove_observer(&self, observer: &Rc<dyn GrammaticalGenderObserver>) {
        self.observers
            .borrow_mut()
            .retain(|registered| !Weak::ptr_eq(registered, &Rc::downgrade(observer)));
    }

    /// `KeyedService::Shutdown`. Stops observing the identity manager, and
    /// notifies the observers. They are removed afterwards, since they must stop
    /// observing.
    pub fn shutdown(&self) {
        self.stop_observing_identity_manager();
        self.notify(|observer| observer.on_grammatical_gender_service_shutdown());
        self.observers.borrow_mut().clear();
    }

    /// `OnPrimaryAccountChanged`.
    pub fn on_primary_account_changed(&self) {
        self.update_grammatical_gender();
    }

    /// `OnExtendedAccountInfoUpdated`. Only the primary account's capabilities
    /// affect the gender.
    pub fn on_extended_account_info_updated(&self, account_id: &str) {
        let Some(identity) = self.identity_manager() else {
            return;
        };
        if identity.primary_account_id().as_deref() != Some(account_id) {
            return;
        }
        self.update_grammatical_gender();
    }

    /// `OnIdentityManagerShutdown`. Only stops observing the identity manager.
    /// The observers are notified when the service itself shuts down, so that
    /// they are notified once.
    pub fn on_identity_manager_shutdown(&self) {
        self.stop_observing_identity_manager();
    }

    fn identity_manager(&self) -> Option<Rc<dyn IdentityManager>> {
        self.identity_manager.borrow().clone()
    }

    fn stop_observing_identity_manager(&self) {
        let observation = self.identity_observation.borrow_mut().take();
        drop(observation);
        let identity = self.identity_manager.borrow_mut().take();
        drop(identity);
    }

    /// `ComputeGrammaticalGender`. `None` if the gender cannot be determined
    /// yet. Without an identity manager (after shutdown) nothing is determined.
    fn compute_grammatical_gender(&self) -> Option<Gender> {
        if !self.feature_enabled {
            return Some(Gender::Other);
        }
        let identity = self.identity_manager()?;
        let Some(account_id) = identity.primary_account_id() else {
            // Signed out users have no grammatical gender preference.
            return Some(Gender::Other);
        };
        let capabilities = identity
            .account_capabilities(&account_id)
            .unwrap_or_default();
        let candidates = [
            (Gender::Feminine, capabilities.feminine),
            (Gender::Masculine, capabilities.masculine),
            (Gender::Neuter, capabilities.neuter),
        ];
        // The first gender whose capability is true wins. If all of them are
        // unknown, the capabilities have not been fetched yet, and the last
        // known gender is kept until they are.
        let mut all_unknown = true;
        for (candidate, value) in candidates {
            if value == Tribool::True {
                return Some(candidate);
            }
            if value != Tribool::Unknown {
                all_unknown = false;
            }
        }
        if all_unknown {
            return None;
        }
        Some(Gender::Other)
    }

    /// `UpdateGrammaticalGender`: recomputes the gender, and notifies the
    /// observers if it has changed.
    fn update_grammatical_gender(&self) {
        let Some(gender) = self.compute_grammatical_gender() else {
            return;
        };
        let current = *self.gender.borrow();
        if current == Some(gender) {
            return;
        }
        *self.gender.borrow_mut() = Some(gender);
        self.notify(|observer| observer.on_grammatical_gender_changed(gender));
    }

    /// Calls `call` on each live observer. No borrow is held during the calls,
    /// so that an observer may add, remove or query observers.
    fn notify(&self, call: impl Fn(&dyn GrammaticalGenderObserver)) {
        let live: Vec<Rc<dyn GrammaticalGenderObserver>> = {
            let mut observers = self.observers.borrow_mut();
            observers.retain(|observer| observer.strong_count() > 0);
            observers.iter().filter_map(Weak::upgrade).collect()
        };
        for observer in &live {
            call(observer.as_ref());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::{BTreeMap, BTreeSet};
    use std::rc::{Rc, Weak};

    use chromium_base::feature::FeatureList;
    use components_signin_s1::tribool::Tribool;
    use components_viz_s3::language_experiments::GRAMMATICAL_GENDER_LOCALIZATION;
    use ui_base_s2::resource_bundle::Gender;

    use super::*;

    const EMAIL: &str = "test@gmail.com";
    const OTHER_EMAIL: &str = "other@gmail.com";

    /// Stands in for `signin::IdentityTestEnvironment`. Its changes notify the
    /// observers in the same way as the identity manager does.
    #[derive(Default)]
    struct FakeIdentityManager {
        primary: RefCell<Option<String>>,
        /// The extended account info of each account, by account id.
        accounts: RefCell<BTreeMap<String, GenderCapabilities>>,
        refresh_tokens: RefCell<BTreeSet<String>>,
        observers: RefCell<Vec<Weak<dyn IdentityManagerObserver>>>,
    }

    impl IdentityManager for FakeIdentityManager {
        fn primary_account_id(&self) -> Option<String> {
            self.primary.borrow().clone()
        }

        fn account_capabilities(&self, account_id: &str) -> Option<GenderCapabilities> {
            self.accounts.borrow().get(account_id).copied()
        }

        fn add_observer(&self, observer: Weak<dyn IdentityManagerObserver>) {
            self.observers.borrow_mut().push(observer);
        }
    }

    impl FakeIdentityManager {
        fn notify(&self, call: impl Fn(&dyn IdentityManagerObserver)) {
            let live: Vec<Rc<dyn IdentityManagerObserver>> = {
                let mut observers = self.observers.borrow_mut();
                observers.retain(|observer| observer.strong_count() > 0);
                observers.iter().filter_map(Weak::upgrade).collect()
            };
            for observer in &live {
                call(observer.as_ref());
            }
        }

        /// `MakeAccountAvailable`: adds an account without capabilities.
        fn make_account_available(&self, email: &str) -> String {
            self.accounts
                .borrow_mut()
                .entry(email.to_string())
                .or_default();
            self.refresh_tokens.borrow_mut().insert(email.to_string());
            self.notify(|observer| observer.on_extended_account_info_updated(email));
            email.to_string()
        }

        /// `MakePrimaryAccountAvailable`.
        fn sign_in(&self, email: &str) -> String {
            let account = self.make_account_available(email);
            self.set_primary_account(&account);
            account
        }

        /// `SetPrimaryAccount` without a refresh token.
        fn set_primary_account(&self, account: &str) {
            *self.primary.borrow_mut() = Some(account.to_string());
            self.notify(|observer| observer.on_primary_account_changed());
        }

        /// `ClearPrimaryAccount`.
        fn clear_primary_account(&self) {
            *self.primary.borrow_mut() = None;
            self.notify(|observer| observer.on_primary_account_changed());
        }

        /// `UpdateAccountInfoForAccount`. The capabilities that are not given
        /// are unknown.
        fn set_capabilities(&self, account: &str, capabilities: GenderCapabilities) {
            self.accounts
                .borrow_mut()
                .insert(account.to_string(), capabilities);
            self.notify(|observer| observer.on_extended_account_info_updated(account));
        }

        /// `RemoveRefreshTokenForPrimaryAccount`: the extended account info goes
        /// too, and no observer is notified.
        fn remove_refresh_token_for_primary_account(&self) {
            let primary = self.primary.borrow().clone();
            if let Some(primary) = primary {
                self.refresh_tokens.borrow_mut().remove(&primary);
                self.accounts.borrow_mut().remove(&primary);
            }
        }

        fn has_primary_account_with_refresh_token(&self) -> bool {
            let primary = self.primary.borrow().clone();
            primary.is_some_and(|primary| self.refresh_tokens.borrow().contains(&primary))
        }

        fn extended_account_info_is_empty(&self, account: &str) -> bool {
            !self.accounts.borrow().contains_key(account)
        }
    }

    /// `FakeObserver` of the test. It records the genders, and observes the
    /// service while `observing` is set.
    #[derive(Default)]
    struct FakeObserver {
        genders: RefCell<Vec<Gender>>,
        shutdown_count: Cell<usize>,
        observing: Cell<bool>,
    }

    impl GrammaticalGenderObserver for FakeObserver {
        fn on_grammatical_gender_changed(&self, gender: Gender) {
            self.genders.borrow_mut().push(gender);
        }

        /// Stops observing the service, as the observer contract requires.
        fn on_grammatical_gender_service_shutdown(&self) {
            self.shutdown_count.set(self.shutdown_count.get() + 1);
            self.observing.set(false);
        }
    }

    /// The capabilities that the test sets. `None` is unknown.
    fn capabilities(
        feminine: Option<bool>,
        masculine: Option<bool>,
        neuter: Option<bool>,
    ) -> GenderCapabilities {
        let tribool = |value: Option<bool>| match value {
            Some(true) => Tribool::True,
            Some(false) => Tribool::False,
            None => Tribool::Unknown,
        };
        GenderCapabilities {
            feminine: tribool(feminine),
            masculine: tribool(masculine),
            neuter: tribool(neuter),
        }
    }

    struct Fixture {
        identity: Rc<FakeIdentityManager>,
        features: FeatureList,
        service: Option<Rc<GrammaticalGenderService>>,
        observer: Rc<FakeObserver>,
    }

    impl Fixture {
        fn new(feature_enabled: bool) -> Self {
            let mut features = FeatureList::default();
            features.set_enabled(&GRAMMATICAL_GENDER_LOCALIZATION, feature_enabled);
            Self {
                identity: Rc::new(FakeIdentityManager::default()),
                features,
                service: None,
                observer: Rc::new(FakeObserver::default()),
            }
        }

        fn sign_in(&self) -> String {
            self.identity.sign_in(EMAIL)
        }

        fn set_capabilities(
            &self,
            account: &str,
            feminine: Option<bool>,
            masculine: Option<bool>,
            neuter: Option<bool>,
        ) {
            self.identity
                .set_capabilities(account, capabilities(feminine, masculine, neuter));
        }

        /// Creates the service, and starts observing it. The observer is not
        /// notified of the gender determined during construction.
        fn create_service(&mut self) -> Rc<GrammaticalGenderService> {
            let identity: Rc<dyn IdentityManager> = self.identity.clone();
            let service = GrammaticalGenderService::new(identity, &self.features);
            let observer: Rc<dyn GrammaticalGenderObserver> = self.observer.clone();
            service.add_observer(&observer);
            self.observer.observing.set(true);
            self.service = Some(Rc::clone(&service));
            service
        }

        fn genders(&self) -> Vec<Gender> {
            self.observer.genders.borrow().clone()
        }
    }

    #[test]
    fn signed_out() {
        let mut fixture = Fixture::new(true);
        let service = fixture.create_service();
        assert_eq!(service.get_grammatical_gender(), Some(Gender::Other));
    }

    #[test]
    fn feminine() {
        let mut fixture = Fixture::new(true);
        let account = fixture.sign_in();
        fixture.set_capabilities(&account, Some(true), Some(false), None);
        let service = fixture.create_service();
        assert_eq!(service.get_grammatical_gender(), Some(Gender::Feminine));
    }

    #[test]
    fn masculine() {
        let mut fixture = Fixture::new(true);
        let account = fixture.sign_in();
        fixture.set_capabilities(&account, Some(false), Some(true), None);
        let service = fixture.create_service();
        assert_eq!(service.get_grammatical_gender(), Some(Gender::Masculine));
    }

    #[test]
    fn no_gender_preference() {
        let mut fixture = Fixture::new(true);
        let account = fixture.sign_in();
        fixture.set_capabilities(&account, Some(false), Some(false), Some(false));
        let service = fixture.create_service();
        assert_eq!(service.get_grammatical_gender(), Some(Gender::Other));
    }

    #[test]
    fn neuter() {
        let mut fixture = Fixture::new(true);
        let account = fixture.sign_in();
        fixture.set_capabilities(&account, Some(false), Some(false), Some(true));
        let service = fixture.create_service();
        assert_eq!(service.get_grammatical_gender(), Some(Gender::Neuter));
    }

    #[test]
    fn first_true_gender_wins() {
        let mut fixture = Fixture::new(true);
        let account = fixture.sign_in();
        fixture.set_capabilities(&account, Some(true), Some(true), Some(true));
        let service = fixture.create_service();
        assert_eq!(service.get_grammatical_gender(), Some(Gender::Feminine));
    }

    #[test]
    fn first_true_gender_wins_after_false() {
        let mut fixture = Fixture::new(true);
        let account = fixture.sign_in();
        fixture.set_capabilities(&account, Some(false), Some(true), Some(true));
        let service = fixture.create_service();
        assert_eq!(service.get_grammatical_gender(), Some(Gender::Masculine));
    }

    #[test]
    fn feature_disabled() {
        let mut fixture = Fixture::new(false);
        let account = fixture.sign_in();
        fixture.set_capabilities(&account, Some(true), Some(false), None);
        let service = fixture.create_service();
        // With the feature disabled, the account's capabilities are ignored.
        assert_eq!(service.get_grammatical_gender(), Some(Gender::Other));

        // The service does not react to account changes.
        fixture.set_capabilities(&account, Some(false), Some(true), Some(false));
        assert_eq!(service.get_grammatical_gender(), Some(Gender::Other));
        assert!(fixture.genders().is_empty());
    }

    #[test]
    fn waits_while_all_capabilities_unknown() {
        let mut fixture = Fixture::new(true);
        let account = fixture.sign_in();
        let service = fixture.create_service();
        // The capabilities have not been fetched yet, so the gender is not reset.
        assert_eq!(service.get_grammatical_gender(), None);
        assert!(fixture.genders().is_empty());

        fixture.set_capabilities(&account, Some(false), Some(true), None);
        assert_eq!(service.get_grammatical_gender(), Some(Gender::Masculine));
        assert_eq!(fixture.genders(), vec![Gender::Masculine]);
    }

    #[test]
    fn does_not_wait_for_some_unknown_capabilities() {
        let mut fixture = Fixture::new(true);
        let account = fixture.sign_in();
        // Neuter is unknown, but the others are known to be false.
        fixture.set_capabilities(&account, Some(false), Some(false), None);
        let service = fixture.create_service();
        assert_eq!(service.get_grammatical_gender(), Some(Gender::Other));
    }

    #[test]
    fn known_true_capability_with_others_unknown() {
        let mut fixture = Fixture::new(true);
        let account = fixture.sign_in();
        let service = fixture.create_service();
        fixture.set_capabilities(&account, None, Some(true), None);
        assert_eq!(service.get_grammatical_gender(), Some(Gender::Masculine));
        assert_eq!(fixture.genders(), vec![Gender::Masculine]);
    }

    #[test]
    fn sign_in_and_sign_out() {
        let mut fixture = Fixture::new(true);
        let service = fixture.create_service();
        let account = fixture.sign_in();
        fixture.set_capabilities(&account, Some(true), Some(false), None);
        assert_eq!(service.get_grammatical_gender(), Some(Gender::Feminine));

        fixture.identity.clear_primary_account();
        assert_eq!(service.get_grammatical_gender(), Some(Gender::Other));
        assert_eq!(fixture.genders(), vec![Gender::Feminine, Gender::Other]);
    }

    #[test]
    fn does_not_reapply_unchanged_gender() {
        let mut fixture = Fixture::new(true);
        let account = fixture.sign_in();
        fixture.set_capabilities(&account, Some(true), Some(false), None);
        let service = fixture.create_service();

        // An account info update with the same gender does not notify observers.
        fixture.set_capabilities(&account, Some(true), Some(false), Some(false));
        assert!(fixture.genders().is_empty());
        assert_eq!(service.get_grammatical_gender(), Some(Gender::Feminine));
    }

    #[test]
    fn shutdown() {
        let mut fixture = Fixture::new(true);
        let account = fixture.sign_in();
        fixture.set_capabilities(&account, Some(true), Some(false), None);
        let service = fixture.create_service();

        service.shutdown();
        assert_eq!(fixture.observer.shutdown_count.get(), 1);
        assert!(!fixture.observer.observing.get());

        fixture.set_capabilities(&account, Some(false), Some(true), Some(false));
        assert_eq!(service.get_grammatical_gender(), Some(Gender::Feminine));
        assert!(fixture.genders().is_empty());
    }

    #[test]
    fn identity_manager_shutdown_notifies_once() {
        let mut fixture = Fixture::new(true);
        let service = fixture.create_service();
        service.on_identity_manager_shutdown();
        assert_eq!(fixture.observer.shutdown_count.get(), 0);

        service.shutdown();
        assert_eq!(fixture.observer.shutdown_count.get(), 1);
        assert!(!fixture.observer.observing.get());
    }

    #[test]
    fn primary_account_switch() {
        let mut fixture = Fixture::new(true);
        let account = fixture.sign_in();
        fixture.set_capabilities(&account, Some(true), Some(false), None);
        let service = fixture.create_service();
        assert_eq!(service.get_grammatical_gender(), Some(Gender::Feminine));

        // Signing out resets to `Gender::Other`, which is kept when switching to
        // an account whose capabilities have not been fetched yet.
        fixture.identity.clear_primary_account();
        let other_account = fixture.identity.make_account_available(OTHER_EMAIL);
        fixture.identity.set_primary_account(&other_account);
        assert_eq!(service.get_grammatical_gender(), Some(Gender::Other));
        assert_eq!(fixture.genders(), vec![Gender::Other]);

        fixture.set_capabilities(&other_account, Some(false), Some(true), None);
        assert_eq!(service.get_grammatical_gender(), Some(Gender::Masculine));
        assert_eq!(fixture.genders(), vec![Gender::Other, Gender::Masculine]);
    }

    #[test]
    fn ignores_non_primary_accounts() {
        let mut fixture = Fixture::new(true);
        let account = fixture.sign_in();
        fixture.set_capabilities(&account, Some(true), Some(false), None);
        let service = fixture.create_service();

        // A non-primary account's capabilities do not affect the gender.
        let other_account = fixture.identity.make_account_available(OTHER_EMAIL);
        fixture.set_capabilities(&other_account, Some(false), Some(true), Some(false));
        assert_eq!(service.get_grammatical_gender(), Some(Gender::Feminine));
        assert!(fixture.genders().is_empty());
    }

    #[test]
    fn extended_account_info_removed() {
        let mut fixture = Fixture::new(true);
        let account = fixture.sign_in();
        fixture.set_capabilities(&account, Some(true), Some(false), None);
        let service = fixture.create_service();

        // Removing the refresh token removes the extended account info of the
        // primary account, so its capabilities are unknown, and the last known
        // gender is kept.
        fixture.identity.remove_refresh_token_for_primary_account();
        assert!(fixture.identity.extended_account_info_is_empty(&account));
        assert_eq!(service.get_grammatical_gender(), Some(Gender::Feminine));
        assert!(fixture.genders().is_empty());
    }

    #[test]
    fn primary_account_without_refresh_token() {
        let mut fixture = Fixture::new(true);
        fixture.identity.set_primary_account(EMAIL);
        fixture.set_capabilities(EMAIL, Some(true), Some(false), None);
        assert!(!fixture.identity.has_primary_account_with_refresh_token());

        let service = fixture.create_service();
        assert_eq!(service.get_grammatical_gender(), Some(Gender::Feminine));
    }
}
