// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `PrefValueStore`, from `components/prefs/pref_value_store.h`.
//!
//! `PrefNotifier` is declared here, since `pref_notifier.h` is not in this
//! slice. It is a plain interface.

use crate::pref_store::{PrefStore, PrefStoreObserver};
use crate::{Value, ValueType};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// Sends preference change notifications to the outside world.
pub trait PrefNotifier {
    /// Sends a change notification for `pref_name`.
    fn on_preference_changed(&self, pref_name: &str);
    /// Sends the initialization completed notification.
    fn on_initialization_completed(&self, succeeded: bool);
}

/// The stores, in order of decreasing precedence. `Default` must be set if
/// any preference is registered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PrefStoreType {
    /// Mandatory policies, such as Windows Group Policy or cloud policy.
    Managed,
    /// Settings for supervised users.
    SupervisedUser,
    /// Preferences set by extensions.
    Extension,
    /// Preferences set by command-line switches.
    CommandLine,
    /// Preferences set by the user.
    User,
    /// Recommended policies.
    Recommended,
    /// Application defaults.
    Default,
}

/// All store types, in order of precedence. C++ `PREF_STORE_TYPE_MAX` is the last.
pub const PREF_STORE_TYPES: [PrefStoreType; 7] = [
    PrefStoreType::Managed,
    PrefStoreType::SupervisedUser,
    PrefStoreType::Extension,
    PrefStoreType::CommandLine,
    PrefStoreType::User,
    PrefStoreType::Recommended,
    PrefStoreType::Default,
];

/// The stores of a `PrefValueStore`. `None` means no store of that type.
#[derive(Default)]
pub struct PrefStores {
    pub managed: Option<Rc<dyn PrefStore>>,
    pub supervised_user: Option<Rc<dyn PrefStore>>,
    pub extension: Option<Rc<dyn PrefStore>>,
    pub command_line: Option<Rc<dyn PrefStore>>,
    pub user: Option<Rc<dyn PrefStore>>,
    pub recommended: Option<Rc<dyn PrefStore>>,
    pub default: Option<Rc<dyn PrefStore>>,
}

/// Forwards a store's notifications to the value store, tagged with the
/// store's type. This is the `PrefStoreKeeper` observer in C++.
struct Forwarder {
    owner: Weak<PrefValueStore>,
    store_type: PrefStoreType,
}

impl PrefStoreObserver for Forwarder {
    fn on_pref_value_changed(&self, key: &str) {
        if let Some(owner) = self.owner.upgrade() {
            owner.on_pref_value_changed(self.store_type, key);
        }
    }

    fn on_initialization_completed(&self, succeeded: bool) {
        if let Some(owner) = self.owner.upgrade() {
            owner.on_initialization_completed(self.store_type, succeeded);
        }
    }
}

/// Holds one store and observes it. Dropping it stops the observation.
struct PrefStoreKeeper {
    owner: Weak<PrefValueStore>,
    store_type: PrefStoreType,
    store: RefCell<Option<Rc<dyn PrefStore>>>,
    observer: RefCell<Option<Rc<dyn PrefStoreObserver>>>,
}

impl PrefStoreKeeper {
    fn new(
        owner: Weak<PrefValueStore>,
        store_type: PrefStoreType,
        store: Option<Rc<dyn PrefStore>>,
    ) -> Self {
        let keeper = Self {
            owner,
            store_type,
            store: RefCell::new(None),
            observer: RefCell::new(None),
        };
        keeper.initialize(store);
        keeper
    }

    /// Replaces the store, moving the observation to the new one.
    fn initialize(&self, store: Option<Rc<dyn PrefStore>>) {
        let old_store = self.store.borrow_mut().take();
        let old_observer = self.observer.borrow_mut().take();
        if let (Some(old_store), Some(old_observer)) = (old_store, old_observer) {
            old_store.remove_observer(&old_observer);
            debug_assert!(!old_store.has_observers());
        }
        if let Some(store) = store {
            let observer: Rc<dyn PrefStoreObserver> = Rc::new(Forwarder {
                owner: self.owner.clone(),
                store_type: self.store_type,
            });
            store.add_observer(&observer);
            *self.observer.borrow_mut() = Some(observer);
            *self.store.borrow_mut() = Some(store);
        }
    }

    fn store(&self) -> Option<Rc<dyn PrefStore>> {
        self.store.borrow().clone()
    }

    fn get_value(&self, name: &str) -> Option<Value> {
        self.store.borrow().as_ref()?.get_value(name)
    }
}

impl Drop for PrefStoreKeeper {
    fn drop(&mut self) {
        let store = self.store.borrow_mut().take();
        let observer = self.observer.borrow_mut().take();
        if let (Some(store), Some(observer)) = (store, observer) {
            store.remove_observer(&observer);
        }
    }
}

/// Looks up preference values in the stores, in order of precedence.
pub struct PrefValueStore {
    managed: PrefStoreKeeper,
    supervised_user: PrefStoreKeeper,
    extension: PrefStoreKeeper,
    command_line: PrefStoreKeeper,
    user: PrefStoreKeeper,
    recommended: PrefStoreKeeper,
    default: PrefStoreKeeper,
    pref_notifier: Rc<dyn PrefNotifier>,
    /// Whether some store failed to initialize.
    initialization_failed: Cell<bool>,
}

impl PrefValueStore {
    /// Creates the value store. Stores that are `None` have no values.
    pub fn new(stores: PrefStores, pref_notifier: Rc<dyn PrefNotifier>) -> Rc<Self> {
        let PrefStores {
            managed,
            supervised_user,
            extension,
            command_line,
            user,
            recommended,
            default,
        } = stores;
        let this = Rc::new_cyclic(|owner| Self {
            managed: PrefStoreKeeper::new(owner.clone(), PrefStoreType::Managed, managed),
            supervised_user: PrefStoreKeeper::new(
                owner.clone(),
                PrefStoreType::SupervisedUser,
                supervised_user,
            ),
            extension: PrefStoreKeeper::new(owner.clone(), PrefStoreType::Extension, extension),
            command_line: PrefStoreKeeper::new(
                owner.clone(),
                PrefStoreType::CommandLine,
                command_line,
            ),
            user: PrefStoreKeeper::new(owner.clone(), PrefStoreType::User, user),
            recommended: PrefStoreKeeper::new(
                owner.clone(),
                PrefStoreType::Recommended,
                recommended,
            ),
            default: PrefStoreKeeper::new(owner.clone(), PrefStoreType::Default, default),
            pref_notifier,
            initialization_failed: Cell::new(false),
        });
        this.check_initialization_completed();
        this
    }

    /// A new value store, with the given stores replaced. A store that is
    /// `None` is kept from this one.
    pub fn clone_and_specialize(
        &self,
        stores: PrefStores,
        pref_notifier: Rc<dyn PrefNotifier>,
    ) -> Rc<Self> {
        let kept = PrefStores {
            managed: stores
                .managed
                .or_else(|| self.store_of(PrefStoreType::Managed)),
            supervised_user: stores
                .supervised_user
                .or_else(|| self.store_of(PrefStoreType::SupervisedUser)),
            extension: stores
                .extension
                .or_else(|| self.store_of(PrefStoreType::Extension)),
            command_line: stores
                .command_line
                .or_else(|| self.store_of(PrefStoreType::CommandLine)),
            user: stores.user.or_else(|| self.store_of(PrefStoreType::User)),
            recommended: stores
                .recommended
                .or_else(|| self.store_of(PrefStoreType::Recommended)),
            default: stores
                .default
                .or_else(|| self.store_of(PrefStoreType::Default)),
        };
        Self::new(kept, pref_notifier)
    }

    /// `InitPrefStore`: sets the store of `store_type`, replacing any earlier
    /// one. The old store stops being observed, and the new one is observed.
    /// `None` leaves the type without a store, as a null `scoped_refptr` does.
    pub fn init_pref_store(
        &self,
        store_type: PrefStoreType,
        pref_store: Option<Rc<dyn PrefStore>>,
    ) {
        self.keeper(store_type).initialize(pref_store);
    }

    fn keeper(&self, store_type: PrefStoreType) -> &PrefStoreKeeper {
        match store_type {
            PrefStoreType::Managed => &self.managed,
            PrefStoreType::SupervisedUser => &self.supervised_user,
            PrefStoreType::Extension => &self.extension,
            PrefStoreType::CommandLine => &self.command_line,
            PrefStoreType::User => &self.user,
            PrefStoreType::Recommended => &self.recommended,
            PrefStoreType::Default => &self.default,
        }
    }

    /// The store of `store_type`, if there is one.
    fn store_of(&self, store_type: PrefStoreType) -> Option<Rc<dyn PrefStore>> {
        self.keeper(store_type).store()
    }

    /// The first store, in order of precedence, that has a value for `name`.
    /// `None` is C++ `INVALID_STORE`.
    pub fn controlling_pref_store_for_pref(&self, name: &str) -> Option<PrefStoreType> {
        PREF_STORE_TYPES
            .into_iter()
            .find(|&store_type| self.pref_value_in_store(name, store_type))
    }

    /// The value for `name` of type `value_type`, from the highest-precedence
    /// store that has one. A value of another type is skipped.
    pub fn get_value(&self, name: &str, value_type: ValueType) -> Option<Value> {
        self.get_value_from_non_default_stores(name, value_type)
            .or_else(|| {
                self.get_value_from_store_with_type(name, value_type, PrefStoreType::Default)
            })
    }

    /// Like `get_value`, but checks only the stores other than the default.
    pub fn get_value_from_non_default_stores(
        &self,
        name: &str,
        value_type: ValueType,
    ) -> Option<Value> {
        PREF_STORE_TYPES
            .into_iter()
            .take_while(|&store_type| store_type != PrefStoreType::Default)
            .find_map(|store_type| {
                self.get_value_from_store_with_type(name, value_type, store_type)
            })
    }

    /// The recommended value for `name` of type `value_type`.
    pub fn get_recommended_value(&self, name: &str, value_type: ValueType) -> Option<Value> {
        self.get_value_from_store_with_type(name, value_type, PrefStoreType::Recommended)
    }

    /// Whether the managed store has `name`, even if overridden.
    pub fn pref_value_in_managed_store(&self, name: &str) -> bool {
        self.pref_value_in_store(name, PrefStoreType::Managed)
    }

    /// Whether the supervised user store has `name`, even if overridden.
    pub fn pref_value_in_supervised_store(&self, name: &str) -> bool {
        self.pref_value_in_store(name, PrefStoreType::SupervisedUser)
    }

    /// Whether the extension store has `name`, even if overridden.
    pub fn pref_value_in_extension_store(&self, name: &str) -> bool {
        self.pref_value_in_store(name, PrefStoreType::Extension)
    }

    /// Whether the user store has `name`, even if overridden.
    pub fn pref_value_in_user_store(&self, name: &str) -> bool {
        self.pref_value_in_store(name, PrefStoreType::User)
    }

    /// Whether the extension store controls `name`.
    pub fn pref_value_from_extension_store(&self, name: &str) -> bool {
        self.controlling_pref_store_for_pref(name) == Some(PrefStoreType::Extension)
    }

    /// Whether the user store controls `name`.
    pub fn pref_value_from_user_store(&self, name: &str) -> bool {
        self.controlling_pref_store_for_pref(name) == Some(PrefStoreType::User)
    }

    /// Whether the recommended store controls `name`.
    pub fn pref_value_from_recommended_store(&self, name: &str) -> bool {
        self.controlling_pref_store_for_pref(name) == Some(PrefStoreType::Recommended)
    }

    /// Whether the default store controls `name`.
    pub fn pref_value_from_default_store(&self, name: &str) -> bool {
        self.controlling_pref_store_for_pref(name) == Some(PrefStoreType::Default)
    }

    /// Whether no store above the user store controls `name`.
    pub fn pref_value_user_modifiable(&self, name: &str) -> bool {
        match self.controlling_pref_store_for_pref(name) {
            Some(store_type) => store_type >= PrefStoreType::User,
            None => true,
        }
    }

    /// Whether no store above the extension store controls `name`.
    pub fn pref_value_extension_modifiable(&self, name: &str) -> bool {
        match self.controlling_pref_store_for_pref(name) {
            Some(store_type) => store_type >= PrefStoreType::Extension,
            None => true,
        }
    }

    /// Replaces the command-line store.
    pub fn update_command_line_pref_store(&self, command_line_prefs: Option<Rc<dyn PrefStore>>) {
        self.keeper(PrefStoreType::CommandLine)
            .initialize(command_line_prefs);
    }

    /// Replaces the extension store.
    pub fn update_extension_pref_store(&self, extension_prefs: Option<Rc<dyn PrefStore>>) {
        self.keeper(PrefStoreType::Extension)
            .initialize(extension_prefs);
    }

    /// Whether every store has finished initializing.
    pub fn is_initialization_complete(&self) -> bool {
        PREF_STORE_TYPES.into_iter().all(|store_type| {
            self.store_of(store_type)
                .is_none_or(|store| store.is_initialization_complete())
        })
    }

    fn pref_value_in_store(&self, name: &str, store_type: PrefStoreType) -> bool {
        self.get_value_from_store(name, store_type).is_some()
    }

    /// Whether `name` has a value in any store from `first` to `last`, inclusive.
    /// Returns false if `first` is after `last`.
    pub fn pref_value_in_store_range(
        &self,
        name: &str,
        first_checked_store: PrefStoreType,
        last_checked_store: PrefStoreType,
    ) -> bool {
        PREF_STORE_TYPES.into_iter().any(|store_type| {
            first_checked_store <= store_type
                && store_type <= last_checked_store
                && self.pref_value_in_store(name, store_type)
        })
    }

    /// The value for `name` in `store_type`, whatever its type.
    fn get_value_from_store(&self, name: &str, store_type: PrefStoreType) -> Option<Value> {
        self.keeper(store_type).get_value(name)
    }

    /// The value for `name` in `store_type`, if it has type `value_type`.
    fn get_value_from_store_with_type(
        &self,
        name: &str,
        value_type: ValueType,
        store_type: PrefStoreType,
    ) -> Option<Value> {
        self.get_value_from_store(name, store_type)
            .filter(|value| ValueType::of(value) == value_type)
    }

    /// Sends a change notification for `path`. A change in a store that is
    /// overridden by a higher one may not change the effective value.
    fn notify_pref_changed(&self, path: &str, _new_store: PrefStoreType) {
        self.pref_notifier.on_preference_changed(path);
    }

    fn on_pref_value_changed(&self, store_type: PrefStoreType, key: &str) {
        self.notify_pref_changed(key, store_type);
    }

    fn on_initialization_completed(&self, _store_type: PrefStoreType, succeeded: bool) {
        if self.initialization_failed.get() {
            return;
        }
        if !succeeded {
            self.initialization_failed.set(true);
            self.pref_notifier.on_initialization_completed(false);
            return;
        }
        self.check_initialization_completed();
    }

    /// Tells the notifier once every store is initialized.
    fn check_initialization_completed(&self) {
        if self.initialization_failed.get() {
            return;
        }
        if PREF_STORE_TYPES.into_iter().all(|store_type| {
            self.store_of(store_type)
                .is_none_or(|store| store.is_initialization_complete())
        }) {
            self.pref_notifier.on_initialization_completed(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pref_value_map::PrefValueMap;
    use crate::Dict;
    use chromium_base::observers::ObserverList;

    const MANAGED_PREF: &str = "this.pref.managed";
    const SUPERVISED_USER_PREF: &str = "this.pref.supervised_user";
    const COMMAND_LINE_PREF: &str = "this.pref.command_line";
    const EXTENSION_PREF: &str = "this.pref.extension";
    const USER_PREF: &str = "this.pref.user";
    const RECOMMENDED_PREF: &str = "this.pref.recommended";
    const DEFAULT_PREF: &str = "this.pref.default";
    const MISSING_PREF: &str = "this.pref.does_not_exist";

    /// The prefs in order, as the columns of the expectation tables below.
    const PREFS: [&str; 8] = [
        MANAGED_PREF,
        SUPERVISED_USER_PREF,
        EXTENSION_PREF,
        COMMAND_LINE_PREF,
        USER_PREF,
        RECOMMENDED_PREF,
        DEFAULT_PREF,
        MISSING_PREF,
    ];

    /// `TestingPrefStore`: a store whose values and notifications the test sets.
    #[derive(Default)]
    struct TestingPrefStore {
        prefs: RefCell<PrefValueMap>,
        observers: ObserverList<dyn PrefStoreObserver>,
        init_complete: Cell<bool>,
    }

    impl TestingPrefStore {
        fn set_string(&self, key: &str, value: &str) {
            self.prefs.borrow_mut().set_string(key, value);
        }

        fn notify_pref_value_changed(&self, key: &str) {
            self.observers
                .notify(|observer| observer.on_pref_value_changed(key));
        }

        fn set_initialization_completed(&self) {
            self.init_complete.set(true);
            self.observers
                .notify(|observer| observer.on_initialization_completed(true));
        }
    }

    impl PrefStore for TestingPrefStore {
        fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
            self.observers.add(observer);
        }
        fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
            self.observers.remove(observer);
        }
        fn has_observers(&self) -> bool {
            !self.observers.is_empty()
        }
        fn is_initialization_complete(&self) -> bool {
            self.init_complete.get()
        }
        fn get_value(&self, key: &str) -> Option<Value> {
            self.prefs.borrow().get_value(key).cloned()
        }
        fn get_values(&self) -> Dict {
            self.prefs.borrow().as_dict()
        }
    }

    /// `MockPrefNotifier`: records the notifications it gets.
    #[derive(Default)]
    struct MockPrefNotifier {
        changed: RefCell<Vec<String>>,
        initialization: RefCell<Vec<bool>>,
    }

    impl MockPrefNotifier {
        fn take_changed(&self) -> Vec<String> {
            std::mem::take(&mut self.changed.borrow_mut())
        }
        fn take_initialization(&self) -> Vec<bool> {
            std::mem::take(&mut self.initialization.borrow_mut())
        }
    }

    impl PrefNotifier for MockPrefNotifier {
        fn on_preference_changed(&self, pref_name: &str) {
            self.changed.borrow_mut().push(pref_name.to_string());
        }
        fn on_initialization_completed(&self, succeeded: bool) {
            self.initialization.borrow_mut().push(succeeded);
        }
    }

    struct Fixture {
        notifier: Rc<MockPrefNotifier>,
        value_store: Rc<PrefValueStore>,
        managed: Rc<TestingPrefStore>,
        supervised_user: Rc<TestingPrefStore>,
        extension: Rc<TestingPrefStore>,
        command_line: Rc<TestingPrefStore>,
        user: Rc<TestingPrefStore>,
        recommended: Rc<TestingPrefStore>,
        default: Rc<TestingPrefStore>,
    }

    fn setup() -> Fixture {
        let managed = Rc::new(TestingPrefStore::default());
        managed.set_string(MANAGED_PREF, "managed:managed");

        let supervised_user = Rc::new(TestingPrefStore::default());
        supervised_user.set_string(MANAGED_PREF, "supervised_user:managed");
        supervised_user.set_string(SUPERVISED_USER_PREF, "supervised_user:supervised_user");

        let extension = Rc::new(TestingPrefStore::default());
        extension.set_string(MANAGED_PREF, "extension:managed");
        extension.set_string(SUPERVISED_USER_PREF, "extension:supervised_user");
        extension.set_string(EXTENSION_PREF, "extension:extension");

        let command_line = Rc::new(TestingPrefStore::default());
        command_line.set_string(MANAGED_PREF, "command_line:managed");
        command_line.set_string(SUPERVISED_USER_PREF, "command_line:supervised_user");
        command_line.set_string(EXTENSION_PREF, "command_line:extension");
        command_line.set_string(COMMAND_LINE_PREF, "command_line:command_line");

        let user = Rc::new(TestingPrefStore::default());
        user.set_string(MANAGED_PREF, "user:managed");
        user.set_string(SUPERVISED_USER_PREF, "supervised_user:supervised_user");
        user.set_string(COMMAND_LINE_PREF, "user:command_line");
        user.set_string(EXTENSION_PREF, "user:extension");
        user.set_string(USER_PREF, "user:user");

        let recommended = Rc::new(TestingPrefStore::default());
        recommended.set_string(MANAGED_PREF, "recommended:managed");
        recommended.set_string(SUPERVISED_USER_PREF, "recommended:supervised_user");
        recommended.set_string(COMMAND_LINE_PREF, "recommended:command_line");
        recommended.set_string(EXTENSION_PREF, "recommended:extension");
        recommended.set_string(USER_PREF, "recommended:user");
        recommended.set_string(RECOMMENDED_PREF, "recommended:recommended");

        let default = Rc::new(TestingPrefStore::default());
        default.set_string(SUPERVISED_USER_PREF, "default:supervised_user");
        default.set_string(MANAGED_PREF, "default:managed");
        default.set_string(COMMAND_LINE_PREF, "default:command_line");
        default.set_string(EXTENSION_PREF, "default:extension");
        default.set_string(USER_PREF, "default:user");
        default.set_string(RECOMMENDED_PREF, "default:recommended");
        default.set_string(DEFAULT_PREF, "default:default");

        let notifier = Rc::new(MockPrefNotifier::default());
        let as_store = |store: &Rc<TestingPrefStore>| Some(store.clone() as Rc<dyn PrefStore>);
        let value_store = PrefValueStore::new(
            PrefStores {
                managed: as_store(&managed),
                supervised_user: as_store(&supervised_user),
                extension: as_store(&extension),
                command_line: as_store(&command_line),
                user: as_store(&user),
                recommended: as_store(&recommended),
                default: as_store(&default),
            },
            notifier.clone(),
        );
        Fixture {
            notifier,
            value_store,
            managed,
            supervised_user,
            extension,
            command_line,
            user,
            recommended,
            default,
        }
    }

    fn get_string(store: &PrefValueStore, name: &str, value_type: ValueType) -> Option<String> {
        match store.get_value(name, value_type) {
            Some(Value::String(text)) => Some(text),
            _ => None,
        }
    }

    /// Checks `predicate` for each pref against `expected`, in the order of `PREFS`.
    fn check(predicate: impl Fn(&str) -> bool, expected: [bool; 8]) {
        for (name, want) in PREFS.iter().zip(expected) {
            assert_eq!(want, predicate(name), "for {name}");
        }
    }

    #[test]
    fn get_value() {
        let f = setup();
        let get = |name| get_string(&f.value_store, name, ValueType::String);
        assert_eq!(Some("managed:managed".to_string()), get(MANAGED_PREF));
        assert_eq!(
            Some("supervised_user:supervised_user".to_string()),
            get(SUPERVISED_USER_PREF)
        );
        assert_eq!(Some("extension:extension".to_string()), get(EXTENSION_PREF));
        assert_eq!(
            Some("command_line:command_line".to_string()),
            get(COMMAND_LINE_PREF)
        );
        assert_eq!(Some("user:user".to_string()), get(USER_PREF));
        assert_eq!(
            Some("recommended:recommended".to_string()),
            get(RECOMMENDED_PREF)
        );
        assert_eq!(Some("default:default".to_string()), get(DEFAULT_PREF));
        // A pref that no store has.
        assert_eq!(None, get(MISSING_PREF));
    }

    #[test]
    fn get_value_skips_values_of_another_type() {
        let f = setup();
        assert_eq!(None, f.value_store.get_value(MANAGED_PREF, ValueType::Int));
    }

    #[test]
    fn get_recommended_value() {
        let f = setup();
        let get = |name| get_string(&f.value_store, name, ValueType::String);
        let recommended = |name| {
            f.value_store
                .get_recommended_value(name, ValueType::String)
                .and_then(|value| value.as_str().map(str::to_string))
        };
        assert_eq!(
            Some("recommended:managed".to_string()),
            recommended(MANAGED_PREF)
        );
        assert_eq!(
            Some("recommended:supervised_user".to_string()),
            recommended(SUPERVISED_USER_PREF)
        );
        assert_eq!(
            Some("recommended:extension".to_string()),
            recommended(EXTENSION_PREF)
        );
        assert_eq!(
            Some("recommended:command_line".to_string()),
            recommended(COMMAND_LINE_PREF)
        );
        assert_eq!(Some("recommended:user".to_string()), recommended(USER_PREF));
        assert_eq!(
            Some("recommended:recommended".to_string()),
            recommended(RECOMMENDED_PREF)
        );
        // No recommended value for these.
        assert_eq!(None, recommended(DEFAULT_PREF));
        assert_eq!(None, recommended(MISSING_PREF));
        assert!(get(DEFAULT_PREF).is_some());
    }

    #[test]
    fn pref_changes() {
        let f = setup();
        let stores = [
            &f.managed,
            &f.supervised_user,
            &f.extension,
            &f.command_line,
            &f.user,
            &f.recommended,
            &f.default,
        ];
        // A pref controlled by the highest-priority store.
        for store in stores {
            store.notify_pref_value_changed(MANAGED_PREF);
            assert_eq!(vec![MANAGED_PREF.to_string()], f.notifier.take_changed());
        }
        // A pref controlled by the user store.
        for store in stores {
            store.notify_pref_value_changed(USER_PREF);
            assert_eq!(vec![USER_PREF.to_string()], f.notifier.take_changed());
        }
        // A pref controlled by the default store.
        for store in stores {
            store.notify_pref_value_changed(DEFAULT_PREF);
            assert_eq!(vec![DEFAULT_PREF.to_string()], f.notifier.take_changed());
        }
    }

    #[test]
    fn on_initialization_completed() {
        let f = setup();
        f.managed.set_initialization_completed();
        f.supervised_user.set_initialization_completed();
        f.extension.set_initialization_completed();
        f.command_line.set_initialization_completed();
        f.recommended.set_initialization_completed();
        f.default.set_initialization_completed();
        assert!(f.notifier.take_initialization().is_empty());
        // The notification is sent only after the last store is done.
        f.user.set_initialization_completed();
        assert_eq!(vec![true], f.notifier.take_initialization());
    }

    #[test]
    fn pref_value_in_managed_store() {
        let f = setup();
        check(
            |name| f.value_store.pref_value_in_managed_store(name),
            [true, false, false, false, false, false, false, false],
        );
    }

    #[test]
    fn pref_value_in_extension_store() {
        let f = setup();
        check(
            |name| f.value_store.pref_value_in_extension_store(name),
            [true, true, true, false, false, false, false, false],
        );
    }

    #[test]
    fn pref_value_in_user_store() {
        let f = setup();
        check(
            |name| f.value_store.pref_value_in_user_store(name),
            [true, true, true, true, true, false, false, false],
        );
    }

    #[test]
    fn pref_value_from_extension_store() {
        let f = setup();
        check(
            |name| f.value_store.pref_value_from_extension_store(name),
            [false, false, true, false, false, false, false, false],
        );
    }

    #[test]
    fn pref_value_from_user_store() {
        let f = setup();
        check(
            |name| f.value_store.pref_value_from_user_store(name),
            [false, false, false, false, true, false, false, false],
        );
    }

    #[test]
    fn pref_value_from_recommended_store() {
        let f = setup();
        check(
            |name| f.value_store.pref_value_from_recommended_store(name),
            [false, false, false, false, false, true, false, false],
        );
    }

    #[test]
    fn pref_value_from_default_store() {
        let f = setup();
        check(
            |name| f.value_store.pref_value_from_default_store(name),
            [false, false, false, false, false, false, true, false],
        );
    }

    #[test]
    fn pref_value_user_modifiable() {
        let f = setup();
        check(
            |name| f.value_store.pref_value_user_modifiable(name),
            [false, false, false, false, true, true, true, true],
        );
    }

    #[test]
    fn pref_value_extension_modifiable() {
        let f = setup();
        check(
            |name| f.value_store.pref_value_extension_modifiable(name),
            [false, false, true, true, true, true, true, true],
        );
    }

    #[test]
    fn init_pref_store_replaces_the_store() {
        let f = setup();
        let replacement = Rc::new(TestingPrefStore::default());
        replacement.set_string(MANAGED_PREF, "replacement:managed");
        f.value_store
            .init_pref_store(PrefStoreType::Managed, Some(replacement.clone()));
        assert_eq!(
            Some(Value::String("replacement:managed".into())),
            f.value_store.get_value(MANAGED_PREF, ValueType::String)
        );
        // The old store is no longer observed, and the new one is.
        assert!(!f.managed.has_observers());
        assert!(replacement.has_observers());
    }

    #[test]
    fn controlling_store_is_the_highest_with_a_value() {
        let f = setup();
        assert_eq!(
            Some(PrefStoreType::Managed),
            f.value_store.controlling_pref_store_for_pref(MANAGED_PREF)
        );
        assert_eq!(
            Some(PrefStoreType::Default),
            f.value_store.controlling_pref_store_for_pref(DEFAULT_PREF)
        );
        assert_eq!(
            None,
            f.value_store.controlling_pref_store_for_pref(MISSING_PREF)
        );
        assert!(!f.value_store.is_initialization_complete());
    }
}
