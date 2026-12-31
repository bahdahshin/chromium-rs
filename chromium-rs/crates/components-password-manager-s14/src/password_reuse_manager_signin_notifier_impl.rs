// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_reuse_manager_signin_notifier_impl.{h,cc}`.
//!
//! The notifier tells a password reuse manager when the user signs out, so
//! that the GAIA password hashes are cleared. It observes the identity manager.

use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::{Rc, Weak};

use components_password_manager_s5::password_manager_metrics_util::{
    log_gaia_password_hash_change, GaiaPasswordHashChange,
};
use components_password_manager_s6::password_reuse_manager::PasswordReuseManager;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s5::account_info::{AccountCapabilitiesApi, AccountInfo};
use components_signin_s6::identity_manager::{
    IdentityManager, IdentityManagerServices, Observer,
    PrimaryAccountChangeEvent as IdentityPrimaryAccountChangeEvent,
};
use components_signin_s6::primary_account_change_event::Type as ChangeType;
use google_apis_gaia_s1::core_account_id::CoreAccountId;

/// The part of the identity manager that the notifier uses: adding and removing
/// an observer, and the primary account of the sync consent level
/// (`GetPrimaryAccountId(ConsentLevel::kSync)`).
pub trait NotifierIdentityManager<C: AccountCapabilitiesApi> {
    /// `ScopedObservation::Observe`: adds `observer` to the observers.
    fn add_notifier_observer(&self, observer: &Rc<dyn Observer<C>>);

    /// `ScopedObservation::Reset`: removes `observer` from the observers.
    fn remove_notifier_observer(&self, observer: &Rc<dyn Observer<C>>);

    /// `GetPrimaryAccountId(signin::ConsentLevel::kSync)`.
    fn primary_account_id_for_sync(&self) -> CoreAccountId;
}

impl<S: IdentityManagerServices> NotifierIdentityManager<S::Capabilities> for IdentityManager<S> {
    fn add_notifier_observer(&self, observer: &Rc<dyn Observer<S::Capabilities>>) {
        self.add_observer(observer);
    }

    fn remove_notifier_observer(&self, observer: &Rc<dyn Observer<S::Capabilities>>) {
        self.remove_observer(observer);
    }

    fn primary_account_id_for_sync(&self) -> CoreAccountId {
        self.get_primary_account_id(ConsentLevel::Sync)
    }
}

/// The calls that the notifier makes on the password reuse manager. Every
/// [`PasswordReuseManager`] has them, through the blanket implementation below.
pub trait GaiaPasswordHashes {
    /// `ClearGaiaPasswordHash(username)`.
    fn clear_gaia_password_hash(&mut self, username: &str);

    /// `ClearAllGaiaPasswordHash()`.
    fn clear_all_gaia_password_hash(&mut self);
}

impl<T: PasswordReuseManager + ?Sized> GaiaPasswordHashes for T {
    fn clear_gaia_password_hash(&mut self, username: &str) {
        PasswordReuseManager::clear_gaia_password_hash(self, username);
    }

    fn clear_all_gaia_password_hash(&mut self) {
        PasswordReuseManager::clear_all_gaia_password_hash(self);
    }
}

/// The state that the observer callbacks use. The observer is held in an `Rc`,
/// because the identity manager keeps only a `Weak` to it.
struct Inner<C: AccountCapabilitiesApi, I: NotifierIdentityManager<C>> {
    // `identity_manager_`: null after the shutdown of the identity manager.
    identity_manager: RefCell<Option<Weak<I>>>,
    // The identity manager that this observes, as `identity_manager_observation_`.
    observation: RefCell<Option<Weak<I>>>,
    // `reuse_manager_` (weak).
    reuse_manager: RefCell<Option<Weak<RefCell<dyn GaiaPasswordHashes>>>>,
    capabilities: PhantomData<fn() -> C>,
}

impl<C: AccountCapabilitiesApi + 'static, I: NotifierIdentityManager<C> + 'static> Inner<C, I> {
    /// `NotifySignedOut()`.
    fn notify_signed_out(&self, username: &str, syncing_account: bool) {
        let reuse_manager = self.reuse_manager.borrow().as_ref().and_then(Weak::upgrade);
        let Some(reuse_manager) = reuse_manager else {
            return;
        };

        log_gaia_password_hash_change(
            GaiaPasswordHashChange::ClearedOnChromeSignout,
            syncing_account,
        );
        if syncing_account {
            reuse_manager.borrow_mut().clear_all_gaia_password_hash();
        } else {
            reuse_manager
                .borrow_mut()
                .clear_gaia_password_hash(username);
        }
    }
}

impl<C: AccountCapabilitiesApi + 'static, I: NotifierIdentityManager<C> + 'static> Observer<C>
    for Inner<C, I>
{
    fn on_primary_account_changed(&self, event_details: &dyn IdentityPrimaryAccountChangeEvent) {
        // Remove this code (crbug.com/40067058) when ConsentLevel::kSync is
        // deleted, since kSignin users are handled by
        // on_extended_account_info_removed().
        let event = event_details.to_event();
        if event.get_event_type_for(ConsentLevel::Sync) == ChangeType::Cleared {
            let email = event.get_previous_state().primary_account.email.clone();
            self.notify_signed_out(&email, true);
        }
    }

    fn on_extended_account_info_removed(&self, info: &AccountInfo<C>) {
        // Only the non-syncing Gaia account sign-out is handled here. The syncing
        // account is handled by on_primary_account_changed().
        let identity_manager = self
            .identity_manager
            .borrow()
            .as_ref()
            .and_then(Weak::upgrade);
        let Some(identity_manager) = identity_manager else {
            return;
        };
        if info.get_account_id() != &identity_manager.primary_account_id_for_sync() {
            self.notify_signed_out(info.get_email(), false);
        }
    }

    fn on_identity_manager_shutdown(&self) {
        // Unlike the C++ `ScopedObservation::Reset()`, the observer is not removed
        // from the identity manager's list here: the identity manager is still
        // notifying its observers when this runs. Only the `Weak` is dropped.
        self.observation.borrow_mut().take();
        self.identity_manager.borrow_mut().take();
    }
}

/// `PasswordReuseManagerSigninNotifierImpl`.
pub struct PasswordReuseManagerSigninNotifierImpl<
    C: AccountCapabilitiesApi + 'static,
    I: NotifierIdentityManager<C> + 'static,
> {
    inner: Rc<Inner<C, I>>,
}

impl<C: AccountCapabilitiesApi + 'static, I: NotifierIdentityManager<C> + 'static>
    PasswordReuseManagerSigninNotifierImpl<C, I>
{
    /// `PasswordReuseManagerSigninNotifierImpl(IdentityManager*)`. The
    /// identity manager is not owned: only a `Weak` to it is kept.
    pub fn new(identity_manager: &Rc<I>) -> Self {
        Self {
            inner: Rc::new(Inner {
                identity_manager: RefCell::new(Some(Rc::downgrade(identity_manager))),
                observation: RefCell::new(None),
                reuse_manager: RefCell::new(None),
                capabilities: PhantomData,
            }),
        }
    }

    /// `SubscribeToSigninEvents(reuse_manager)`. Starts observing the identity
    /// manager. Does nothing when the identity manager has been shut down (the
    /// C++ `Observe(nullptr)` would crash).
    pub fn subscribe_to_signin_events(
        &mut self,
        reuse_manager: Weak<RefCell<dyn GaiaPasswordHashes>>,
    ) {
        *self.inner.reuse_manager.borrow_mut() = Some(reuse_manager);
        let identity_manager = self
            .inner
            .identity_manager
            .borrow()
            .as_ref()
            .and_then(Weak::upgrade);
        let Some(identity_manager) = identity_manager else {
            return;
        };
        let observer: Rc<dyn Observer<C>> = self.inner.clone();
        identity_manager.add_notifier_observer(&observer);
        *self.inner.observation.borrow_mut() = Some(Rc::downgrade(&identity_manager));
    }

    /// `UnsubscribeFromSigninEvents()`.
    pub fn unsubscribe_from_signin_events(&mut self) {
        let observed = self.inner.observation.borrow_mut().take();
        let Some(identity_manager) = observed.as_ref().and_then(Weak::upgrade) else {
            return;
        };
        let observer: Rc<dyn Observer<C>> = self.inner.clone();
        identity_manager.remove_notifier_observer(&observer);
    }

    /// Delivers `OnPrimaryAccountChanged()`, the callback of the identity
    /// manager's observers, to this notifier.
    pub fn on_primary_account_changed(&self, event: &dyn IdentityPrimaryAccountChangeEvent) {
        self.inner.on_primary_account_changed(event);
    }

    /// Delivers `OnExtendedAccountInfoRemoved()` to this notifier.
    pub fn on_extended_account_info_removed(&self, info: &AccountInfo<C>) {
        self.inner.on_extended_account_info_removed(info);
    }

    /// Delivers `OnIdentityManagerShutdown()` to this notifier.
    pub fn on_identity_manager_shutdown(&self) {
        self.inner.on_identity_manager_shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;
    use components_signin_s1::consent_level::ConsentLevel as Level;
    use components_signin_s1::tribool::Tribool;
    use components_signin_s2::signin_metrics::ProfileSignout;
    use components_signin_s5::account_info::{AccountInfoBuilder, CoreAccountInfo};
    use components_signin_s6::primary_account_change_event::{
        EventSource, PrimaryAccountChangeEvent as ChangeEvent, State,
    };
    use google_apis_gaia_s1::gaia_id::GaiaId;

    /// Capabilities of the test accounts. They are not used by the notifier.
    #[derive(Clone, Default, Debug)]
    struct TestCapabilities;

    impl AccountCapabilitiesApi for TestCapabilities {
        fn update_with(&mut self, _other: &Self) -> bool {
            false
        }
        fn is_subject_to_enterprise_features(&self) -> Tribool {
            Tribool::Unknown
        }
        fn can_use_edu_features(&self) -> Tribool {
            Tribool::Unknown
        }
        fn can_have_email_address_displayed(&self) -> Tribool {
            Tribool::Unknown
        }
    }

    /// Records the calls on the password hashes. Stands in for the password
    /// reuse manager.
    #[derive(Default)]
    struct FakeReuseManager {
        cleared_usernames: Vec<String>,
        clear_all_count: usize,
    }

    impl GaiaPasswordHashes for FakeReuseManager {
        fn clear_gaia_password_hash(&mut self, username: &str) {
            self.cleared_usernames.push(username.to_owned());
        }
        fn clear_all_gaia_password_hash(&mut self) {
            self.clear_all_count += 1;
        }
    }

    /// Stands in for the identity manager: it keeps the observers and the
    /// primary account of the sync consent level.
    #[derive(Default)]
    struct FakeIdentityManager {
        observers: RefCell<Vec<Rc<dyn Observer<TestCapabilities>>>>,
        primary_for_sync: RefCell<CoreAccountId>,
    }

    impl NotifierIdentityManager<TestCapabilities> for FakeIdentityManager {
        fn add_notifier_observer(&self, observer: &Rc<dyn Observer<TestCapabilities>>) {
            self.observers.borrow_mut().push(observer.clone());
        }
        fn remove_notifier_observer(&self, observer: &Rc<dyn Observer<TestCapabilities>>) {
            self.observers
                .borrow_mut()
                .retain(|o| !Rc::ptr_eq(o, observer));
        }
        fn primary_account_id_for_sync(&self) -> CoreAccountId {
            self.primary_for_sync.borrow().clone()
        }
    }

    impl FakeIdentityManager {
        /// Makes `account` the primary account of the sync consent level.
        fn set_primary(&self, account: &CoreAccountInfo) {
            *self.primary_for_sync.borrow_mut() = account.account_id.clone();
        }

        /// Sends the primary account change event to the observers, as the identity
        /// manager does.
        fn notify_primary_changed(&self, event: &TestEvent) {
            let observers = self.observers.borrow().clone();
            for observer in observers {
                observer.on_primary_account_changed(event);
            }
        }

        /// Sends the removal of the extended account info to the observers.
        fn notify_extended_removed(&self, info: &AccountInfo<TestCapabilities>) {
            let observers = self.observers.borrow().clone();
            for observer in observers {
                observer.on_extended_account_info_removed(info);
            }
        }
    }

    /// A primary account change event that the identity manager would send.
    struct TestEvent(ChangeEvent);

    impl IdentityPrimaryAccountChangeEvent for TestEvent {
        fn current_primary_account_id(&self) -> CoreAccountId {
            self.0
                .get_current_state()
                .primary_account
                .account_id
                .clone()
        }
        fn current_consent_level(&self) -> Level {
            self.0.get_current_state().consent_level
        }
        fn to_event(&self) -> ChangeEvent {
            self.0.clone()
        }
    }

    fn core_account(gaia: &str, email: &str) -> CoreAccountInfo {
        let gaia_id = GaiaId::new(gaia.to_owned());
        CoreAccountInfo {
            account_id: CoreAccountId::from_gaia_id(&gaia_id),
            gaia: gaia_id,
            email: email.to_owned(),
            is_under_advanced_protection: false,
        }
    }

    /// The event of signing out the primary account at the signin consent level,
    /// which is the change that clears the sync account.
    fn sign_out_event(account: &CoreAccountInfo) -> TestEvent {
        let previous = State::new(account.clone(), Level::Sync);
        let current = State::new(CoreAccountInfo::default(), Level::Signin);
        TestEvent(ChangeEvent::new(
            previous,
            current,
            EventSource::ProfileSignout(ProfileSignout::UserClickedSignoutSettings),
        ))
    }

    fn account_info(account: &CoreAccountInfo) -> AccountInfo<TestCapabilities> {
        AccountInfoBuilder::<TestCapabilities>::new(&account.gaia, &account.email)
            .build(&FeatureList::default())
    }

    fn reuse_manager_handle(
        reuse_manager: &Rc<RefCell<FakeReuseManager>>,
    ) -> Weak<RefCell<dyn GaiaPasswordHashes>> {
        let handle: Rc<RefCell<dyn GaiaPasswordHashes>> = reuse_manager.clone();
        Rc::downgrade(&handle)
    }

    #[test]
    fn subscribed_clears_all_hashes_on_sign_out() {
        let identity_manager = Rc::new(FakeIdentityManager::default());
        let test_account = core_account("1234", "test@example.com");
        identity_manager.set_primary(&test_account);
        let reuse_manager = Rc::new(RefCell::new(FakeReuseManager::default()));

        let mut notifier = PasswordReuseManagerSigninNotifierImpl::new(&identity_manager);
        notifier.subscribe_to_signin_events(reuse_manager_handle(&reuse_manager));
        identity_manager.set_primary(&CoreAccountInfo::default());
        identity_manager.notify_primary_changed(&sign_out_event(&test_account));
        notifier.unsubscribe_from_signin_events();

        assert_eq!(reuse_manager.borrow().clear_all_count, 1);
        assert!(reuse_manager.borrow().cleared_usernames.is_empty());
    }

    #[test]
    fn unsubscribed_does_not_clear_hashes() {
        let identity_manager = Rc::new(FakeIdentityManager::default());
        let test_account = core_account("1234", "test@example.com");
        identity_manager.set_primary(&test_account);
        let reuse_manager = Rc::new(RefCell::new(FakeReuseManager::default()));

        let mut notifier = PasswordReuseManagerSigninNotifierImpl::new(&identity_manager);
        notifier.subscribe_to_signin_events(reuse_manager_handle(&reuse_manager));
        notifier.unsubscribe_from_signin_events();
        identity_manager.set_primary(&CoreAccountInfo::default());
        identity_manager.notify_primary_changed(&sign_out_event(&test_account));

        assert_eq!(reuse_manager.borrow().clear_all_count, 0);
        assert!(identity_manager.observers.borrow().is_empty());
    }

    #[test]
    fn sign_out_of_content_area_account_clears_its_hash() {
        let identity_manager = Rc::new(FakeIdentityManager::default());
        let primary = core_account("1234", "username");
        let secondary = core_account("5678", "username2");
        identity_manager.set_primary(&primary);
        let reuse_manager = Rc::new(RefCell::new(FakeReuseManager::default()));

        let mut notifier = PasswordReuseManagerSigninNotifierImpl::new(&identity_manager);
        notifier.subscribe_to_signin_events(reuse_manager_handle(&reuse_manager));

        // The secondary account is removed while the primary one stays.
        identity_manager.notify_extended_removed(&account_info(&secondary));
        assert_eq!(reuse_manager.borrow().cleared_usernames, vec!["username2"]);

        // The primary account is cleared, then its info is removed.
        identity_manager.set_primary(&CoreAccountInfo::default());
        identity_manager.notify_extended_removed(&account_info(&primary));
        identity_manager.notify_primary_changed(&sign_out_event(&primary));
        notifier.unsubscribe_from_signin_events();

        assert_eq!(
            reuse_manager.borrow().cleared_usernames,
            vec!["username2", "username"]
        );
        assert_eq!(reuse_manager.borrow().clear_all_count, 1);
    }
}
