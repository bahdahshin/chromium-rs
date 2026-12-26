// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/nigori/sync_encryption_handler_observer_list.{h,cc}`.

use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_base::time::Time;
use components_sync_base_2::DataTypeSet;
use components_sync_s1::base::custom_passphrase_bootstrap_token::CustomPassphraseBootstrapToken;
use components_sync_s1::base::passphrase_enums::PassphraseType;
use components_sync_s1::engine::sync_encryption_handler::SyncEncryptionHandlerObserver;

/// `syncer::SyncEncryptionHandlerObserverList`: the observers of a sync
/// encryption handler, and the notifications to them. The observers are held
/// weakly, as the C++ list does not own them.
///
/// `V` is the verifier type that the observers receive, and `C` is the type
/// of the cryptographer.
pub struct SyncEncryptionHandlerObserverList<V, C: ?Sized + 'static> {
    observers: ObserverList<dyn SyncEncryptionHandlerObserver<Verifier = V, Cryptographer = C>>,
}

impl<V, C: ?Sized + 'static> Default for SyncEncryptionHandlerObserverList<V, C> {
    fn default() -> Self {
        Self::new()
    }
}

impl<V, C: ?Sized + 'static> SyncEncryptionHandlerObserverList<V, C> {
    /// The C++ default constructor.
    pub fn new() -> Self {
        Self {
            observers: ObserverList::default(),
        }
    }

    /// `AddObserver`.
    pub fn add_observer(
        &self,
        observer: &Rc<dyn SyncEncryptionHandlerObserver<Verifier = V, Cryptographer = C>>,
    ) {
        self.observers.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(
        &self,
        observer: &Rc<dyn SyncEncryptionHandlerObserver<Verifier = V, Cryptographer = C>>,
    ) {
        self.observers.remove(observer);
    }

    /// `NotifyPassphraseRequired`. `clone_verifier` makes one verifier for each
    /// observer, as the C++ `verifier.Clone()` does for each observer.
    pub fn notify_passphrase_required(&self, mut clone_verifier: impl FnMut() -> V) {
        self.observers.notify(|observer| {
            observer.on_passphrase_required(Box::new(clone_verifier()));
        });
    }

    /// `NotifyPassphraseAccepted`.
    pub fn notify_passphrase_accepted(&self, bootstrap_token: &CustomPassphraseBootstrapToken) {
        self.observers
            .notify(|observer| observer.on_passphrase_accepted(bootstrap_token));
    }

    /// `NotifyTrustedVaultKeyRequired`.
    pub fn notify_trusted_vault_key_required(&self) {
        self.observers
            .notify(|observer| observer.on_trusted_vault_key_required());
    }

    /// `NotifyTrustedVaultKeyAccepted`.
    pub fn notify_trusted_vault_key_accepted(&self) {
        self.observers
            .notify(|observer| observer.on_trusted_vault_key_accepted());
    }

    /// `NotifyKeystoreKeysRequired`.
    pub fn notify_keystore_keys_required(&self) {
        self.observers
            .notify(|observer| observer.on_keystore_keys_required());
    }

    /// `NotifyKeystoreKeysAccepted`.
    pub fn notify_keystore_keys_accepted(&self) {
        self.observers
            .notify(|observer| observer.on_keystore_keys_accepted());
    }

    /// `NotifyEncryptedTypesChanged`.
    pub fn notify_encrypted_types_changed(
        &self,
        encrypted_types: DataTypeSet,
        encrypt_everything: bool,
    ) {
        self.observers.notify(|observer| {
            observer.on_encrypted_types_changed(encrypted_types, encrypt_everything)
        });
    }

    /// `NotifyCryptographerStateChanged`. The C++ takes a `Cryptographer*`,
    /// and its unit test passes null. Here the cryptographer is a reference, so
    /// null cannot be passed.
    pub fn notify_cryptographer_state_changed(&self, cryptographer: &C, has_pending_keys: bool) {
        self.observers.notify(|observer| {
            observer.on_cryptographer_state_changed(cryptographer, has_pending_keys)
        });
    }

    /// `NotifyPassphraseTypeChanged`.
    pub fn notify_passphrase_type_changed(
        &self,
        passphrase_type: PassphraseType,
        passphrase_time: Time,
    ) {
        self.observers.notify(|observer| {
            observer.on_passphrase_type_changed(passphrase_type, passphrase_time)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A `MockObserver` in place of gmock. It records the name of each call,
    /// and the verifier it receives. A call that the test does not expect makes
    /// the test fail, as a `StrictMock` does.
    #[derive(Default)]
    struct RecordingObserver {
        calls: RefCell<Vec<String>>,
        verifiers: RefCell<Vec<u32>>,
    }

    impl RecordingObserver {
        fn record(&self, name: &str) {
            self.calls.borrow_mut().push(name.to_owned());
        }
    }

    impl SyncEncryptionHandlerObserver for RecordingObserver {
        type Verifier = u32;
        type Cryptographer = ();

        fn on_passphrase_required(&self, verifier: Box<u32>) {
            self.record("OnPassphraseRequired");
            self.verifiers.borrow_mut().push(*verifier);
        }

        fn on_passphrase_accepted(&self, _bootstrap_token: &CustomPassphraseBootstrapToken) {
            self.record("OnPassphraseAccepted");
        }

        fn on_trusted_vault_key_required(&self) {
            self.record("OnTrustedVaultKeyRequired");
        }

        fn on_trusted_vault_key_accepted(&self) {
            self.record("OnTrustedVaultKeyAccepted");
        }

        fn on_keystore_keys_required(&self) {
            self.record("OnKeystoreKeysRequired");
        }

        fn on_keystore_keys_accepted(&self) {
            self.record("OnKeystoreKeysAccepted");
        }

        fn on_encrypted_types_changed(&self, _encrypted_types: DataTypeSet, _everything: bool) {
            self.record("OnEncryptedTypesChanged");
        }

        fn on_cryptographer_state_changed(&self, _cryptographer: &(), _has_pending_keys: bool) {
            self.record("OnCryptographerStateChanged");
        }

        fn on_passphrase_type_changed(&self, _passphrase_type: PassphraseType, _time: Time) {
            self.record("OnPassphraseTypeChanged");
        }
    }

    type List = SyncEncryptionHandlerObserverList<u32, ()>;

    fn observer_in(list: &List) -> Rc<RecordingObserver> {
        let observer = Rc::new(RecordingObserver::default());
        let as_dyn: Rc<dyn SyncEncryptionHandlerObserver<Verifier = u32, Cryptographer = ()>> =
            observer.clone();
        list.add_observer(&as_dyn);
        observer
    }

    #[test]
    fn should_notify_passphrase_required() {
        let list = List::new();
        let observer = observer_in(&list);
        list.notify_passphrase_required(|| 7);
        assert_eq!(*observer.calls.borrow(), ["OnPassphraseRequired"]);
        assert_eq!(*observer.verifiers.borrow(), [7]);
    }

    #[test]
    fn should_notify_passphrase_accepted() {
        let list = List::new();
        let observer = observer_in(&list);
        list.notify_passphrase_accepted(&CustomPassphraseBootstrapToken::default());
        assert_eq!(*observer.calls.borrow(), ["OnPassphraseAccepted"]);
    }

    #[test]
    fn should_notify_trusted_vault_key_required() {
        let list = List::new();
        let observer = observer_in(&list);
        list.notify_trusted_vault_key_required();
        assert_eq!(*observer.calls.borrow(), ["OnTrustedVaultKeyRequired"]);
    }

    #[test]
    fn should_notify_trusted_vault_key_accepted() {
        let list = List::new();
        let observer = observer_in(&list);
        list.notify_trusted_vault_key_accepted();
        assert_eq!(*observer.calls.borrow(), ["OnTrustedVaultKeyAccepted"]);
    }

    #[test]
    fn should_notify_keystore_keys_required() {
        let list = List::new();
        let observer = observer_in(&list);
        list.notify_keystore_keys_required();
        assert_eq!(*observer.calls.borrow(), ["OnKeystoreKeysRequired"]);
    }

    #[test]
    fn should_notify_keystore_keys_accepted() {
        let list = List::new();
        let observer = observer_in(&list);
        list.notify_keystore_keys_accepted();
        assert_eq!(*observer.calls.borrow(), ["OnKeystoreKeysAccepted"]);
    }

    #[test]
    fn should_notify_encrypted_types_changed() {
        let list = List::new();
        let observer = observer_in(&list);
        list.notify_encrypted_types_changed(DataTypeSet::default(), true);
        assert_eq!(*observer.calls.borrow(), ["OnEncryptedTypesChanged"]);
    }

    #[test]
    fn should_notify_cryptographer_state_changed() {
        let list = List::new();
        let observer = observer_in(&list);
        list.notify_cryptographer_state_changed(&(), true);
        assert_eq!(*observer.calls.borrow(), ["OnCryptographerStateChanged"]);
    }

    #[test]
    fn should_notify_passphrase_type_changed() {
        let list = List::new();
        let observer = observer_in(&list);
        list.notify_passphrase_type_changed(PassphraseType::ImplicitPassphrase, Time::default());
        assert_eq!(*observer.calls.borrow(), ["OnPassphraseTypeChanged"]);
    }

    #[test]
    fn should_not_notify_removed_observer() {
        let list = List::new();
        let observer = observer_in(&list);
        let as_dyn: Rc<dyn SyncEncryptionHandlerObserver<Verifier = u32, Cryptographer = ()>> =
            observer.clone();
        list.remove_observer(&as_dyn);
        list.notify_trusted_vault_key_required();
        assert!(observer.calls.borrow().is_empty());
    }

    #[test]
    fn should_not_notify_unregistered_observer() {
        let list = List::new();
        let observer = Rc::new(RecordingObserver::default());
        list.notify_passphrase_required(|| 1);
        list.notify_trusted_vault_key_required();
        assert!(observer.calls.borrow().is_empty());
    }
}
