// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/settings/cros_settings.{h,cc}`.
//!
//! `CrosSettings` holds the providers of the ChromeOS settings, and gives the
//! value of a setting from the first provider that serves its path.
//!
//! Differences from the C++ class:
//!
//! * The C++ class is a process singleton that `Get()` returns. chromium-base
//!   has no process-wide object, so the owner keeps the instance. [`new`] and
//!   [`is_initialized`] keep the C++ rule of one instance per thread.
//! * chromium-base has no process-wide command line. The command line is given
//!   to [`new`] and used by `IsUserAllowlisted`, as the C++ uses
//!   `CommandLine::ForCurrentProcess()`.
//! * The C++ `base::Value*` results are `Option<&Value>`. The C++ out parameters
//!   are `Option` results.
//! * Providers are identified by their address, not by a pointer that the C++
//!   keeps. The supervised-user provider is kept as an id of the provider
//!   list.
//!
//! [`new`]: CrosSettings::new
//! [`is_initialized`]: CrosSettings::is_initialized

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use ash_constants_s1::ash_switches::should_skip_oobe_post_login;
use chromium_base::command_line::CommandLine;
use chromium_base::observers::{CallbackList, Subscription};
use chromium_base::value::{Dict, List, Value};
use components_user_manager_s1::user_type::UserType;
use google_apis_gaia_s1::gaia_auth_util::{canonicalize_email, sanitize_email};

use crate::cros_settings_names::{
    K_ACCOUNTS_PREF_ALLOW_NEW_USER, K_ACCOUNTS_PREF_FAMILY_LINK_ACCOUNTS_ALLOWED,
    K_ACCOUNTS_PREF_USERS, K_CROS_SETTINGS_PREFIX,
};
use crate::cros_settings_provider::{CrosSettingsProvider, NotifyObserversCallback, TrustedStatus};

thread_local! {
    /// Whether a `CrosSettings` exists on this thread: the C++ `g_cros_settings`.
    static INITIALIZED: Cell<bool> = const { Cell::new(false) };
}

/// The observer lists by setting path. `BTreeMap` gives the order of
/// `std::map<std::string, ..., std::less<>>`.
type SettingsObservers = RefCell<BTreeMap<String, Rc<CallbackList<()>>>>;

/// A provider in the list, with the id that `supervised_user_provider_id`
/// refers to.
struct ProviderEntry {
    id: u64,
    provider: Box<dyn CrosSettingsProvider>,
}

/// `CrosSettings`: the ChromeOS settings of one thread.
pub struct CrosSettings {
    /// The command line of the process, used by `IsUserAllowlisted`.
    command_line: CommandLine,
    /// `providers_`: the providers, in the order they were added.
    providers: Vec<ProviderEntry>,
    next_provider_id: u64,
    /// `supervised_user_cros_settings_provider_`: the id of the provider in
    /// `providers`, if one was set.
    supervised_user_provider_id: Option<u64>,
    /// `settings_observers_`. Shared with the notify callbacks of the
    /// providers.
    settings_observers: Rc<SettingsObservers>,
}

impl CrosSettings {
    /// The constructor of the C++ class: creates an instance with no providers.
    ///
    /// # Panics
    ///
    /// Panics when another `CrosSettings` exists on this thread, as the C++
    /// CHECK does.
    pub fn new(command_line: CommandLine) -> Self {
        INITIALIZED.with(|initialized| {
            assert!(!initialized.get(), "CrosSettings already exists");
            initialized.set(true);
        });
        Self {
            command_line,
            providers: Vec::new(),
            next_provider_id: 0,
            supervised_user_provider_id: None,
            settings_observers: Rc::new(RefCell::new(BTreeMap::new())),
        }
    }

    /// `IsInitialized()`: whether a `CrosSettings` exists on this thread.
    pub fn is_initialized() -> bool {
        INITIALIZED.with(Cell::get)
    }

    /// `IsCrosSettings(path)`: whether `path` is under the `cros.` prefix.
    pub fn is_cros_settings(path: &str) -> bool {
        path.starts_with(K_CROS_SETTINGS_PREFIX)
    }

    /// `GetPref(path)`: the value of `path` from the provider that serves it.
    ///
    /// # Panics
    ///
    /// Panics when no provider serves `path`, as the C++ NOTREACHED does.
    pub fn get_pref(&self, path: &str) -> Option<&Value> {
        let Some(provider) = self.get_provider(path) else {
            panic!("{path} preference was not found in the signed settings.");
        };
        provider.get(path)
    }

    /// `PrepareTrustedValues(callback)`: asks every provider, in order, for
    /// trusted values. The callback is given to the first provider that needs
    /// to wait. Stops at the first provider that is not `Trusted`.
    pub fn prepare_trusted_values(&mut self, callback: Option<Box<dyn FnOnce()>>) -> TrustedStatus {
        let mut callback = callback;
        for entry in &mut self.providers {
            let status = entry.provider.prepare_trusted_values(&mut callback);
            if status != TrustedStatus::Trusted {
                return status;
            }
        }
        TrustedStatus::Trusted
    }

    /// `GetBoolean(path)`: `None` when the value is not a boolean.
    pub fn get_boolean(&self, path: &str) -> Option<bool> {
        self.get_pref(path)?.as_bool()
    }

    /// `GetInteger(path)`: `None` when the value is not an integer.
    pub fn get_integer(&self, path: &str) -> Option<i32> {
        self.get_pref(path)?.as_int()
    }

    /// `GetDouble(path)`: accepts whole numbers too, as `GetIfDouble` does.
    pub fn get_double(&self, path: &str) -> Option<f64> {
        self.get_pref(path)?.as_double()
    }

    /// `GetString(path)`: `None` when the value is not a string.
    pub fn get_string(&self, path: &str) -> Option<String> {
        self.get_pref(path)?.as_str().map(str::to_owned)
    }

    /// `GetList(path)`: `None` when the value is not a list.
    pub fn get_list(&self, path: &str) -> Option<&List> {
        self.get_pref(path)?.as_list()
    }

    /// `GetDictionary(path)`: `None` when the value is not a dictionary.
    pub fn get_dictionary(&self, path: &str) -> Option<&Dict> {
        self.get_pref(path)?.as_dict()
    }

    /// `IsUserAllowlisted(username, wildcard_match, user_type)`.
    pub fn is_user_allowlisted(
        &self,
        username: &str,
        wildcard_match: Option<&mut bool>,
        user_type: Option<UserType>,
    ) -> bool {
        // Skip allowlist check for tests.
        if should_skip_oobe_post_login(&self.command_line) {
            return true;
        }
        let allow_new_user = self
            .get_boolean(K_ACCOUNTS_PREF_ALLOW_NEW_USER)
            .unwrap_or(false);
        if allow_new_user {
            return true;
        }
        if self.find_email_in_list_at_path(K_ACCOUNTS_PREF_USERS, username, wildcard_match) {
            return true;
        }
        let family_link_allowed = self
            .get_boolean(K_ACCOUNTS_PREF_FAMILY_LINK_ACCOUNTS_ALLOWED)
            .unwrap_or(false);
        family_link_allowed && user_type == Some(UserType::Child)
    }

    /// `FindEmailInList(path, email, wildcard_match)`: searches the list at
    /// `path`. When `path` is not a list, the result is `false`.
    pub fn find_email_in_list_at_path(
        &self,
        path: &str,
        email: &str,
        wildcard_match: Option<&mut bool>,
    ) -> bool {
        let Some(list) = self.get_list(path) else {
            if let Some(wildcard_match) = wildcard_match {
                *wildcard_match = false;
            }
            return false;
        };
        Self::find_email_in_list(list, email, wildcard_match)
    }

    /// `FindEmailInList(list, email, wildcard_match)`. An entry that is not a
    /// string ends the process in C++, and panics here.
    ///
    /// Sets `wildcard_match` to whether the entry matched through a `*@domain`
    /// wildcard. An exact match returns `true` at once, and leaves
    /// `wildcard_match` `false`, as in C++.
    ///
    /// # Panics
    ///
    /// Panics when an entry of `list` is not a string, as the C++ NOTREACHED
    /// does.
    pub fn find_email_in_list(list: &List, email: &str, wildcard_match: Option<&mut bool>) -> bool {
        let mut wildcard_match = wildcard_match;
        let canonicalized_email = canonicalize_email(&sanitize_email(email));
        let wildcard_email = match canonicalized_email.find('@') {
            Some(at_pos) => format!("*{}", &canonicalized_email[at_pos..]),
            None => String::new(),
        };
        if let Some(wildcard_match) = wildcard_match.as_deref_mut() {
            *wildcard_match = false;
        }
        let mut found_wildcard_match = false;
        for entry in list {
            let Value::String(entry_text) = entry else {
                panic!("CrosSettings: an entry of the list is not a string");
            };
            let canonicalized_entry = canonicalize_email(&sanitize_email(entry_text));
            if canonicalized_entry != wildcard_email && canonicalized_entry == canonicalized_email {
                return true;
            }
            // A wildcard match does not end the search: an exact match further
            // down the list takes precedence.
            if canonicalized_entry == wildcard_email {
                found_wildcard_match = true;
            }
        }
        if let Some(wildcard_match) = wildcard_match {
            *wildcard_match = found_wildcard_match;
        }
        found_wildcard_match
    }

    /// `SetSupervisedUserCrosSettingsProvider(provider)`. Can be called once.
    ///
    /// # Panics
    ///
    /// Panics when a supervised-user provider was set before, as the C++ CHECK
    /// does.
    pub fn set_supervised_user_cros_settings_provider(
        &mut self,
        provider: Box<dyn CrosSettingsProvider>,
    ) {
        assert!(
            self.supervised_user_provider_id.is_none(),
            "the supervised-user provider was set before"
        );
        let id = self.add_provider_entry(provider);
        self.supervised_user_provider_id = Some(id);
    }

    /// `supervised_user_cros_settings_provider()`: the provider that was set
    /// with `set_supervised_user_cros_settings_provider`, if it is still in the
    /// list.
    pub fn supervised_user_cros_settings_provider(&self) -> Option<&dyn CrosSettingsProvider> {
        let id = self.supervised_user_provider_id?;
        self.providers
            .iter()
            .find(|entry| entry.id == id)
            .map(|entry| entry.provider.as_ref())
    }

    /// `AddSettingsProvider(provider)`. Always returns `true`.
    pub fn add_settings_provider(&mut self, provider: Box<dyn CrosSettingsProvider>) -> bool {
        self.add_provider_entry(provider);
        true
    }

    /// `RemoveSettingsProvider(provider)`: takes the provider back out of the
    /// list. `provider` is the address of the provider (see the test below),
    /// compared as in C++. Returns `None` when it is not in the list.
    pub fn remove_settings_provider(
        &mut self,
        provider: *const (),
    ) -> Option<Box<dyn CrosSettingsProvider>> {
        let index = self.providers.iter().position(|entry| {
            std::ptr::addr_eq(
                entry.provider.as_ref() as *const dyn CrosSettingsProvider,
                provider,
            )
        })?;
        Some(self.providers.remove(index).provider)
    }

    /// `AddSettingsObserver(path, callback)`: the callback runs when the
    /// setting at `path` changes. Dropping the subscription removes it.
    pub fn add_settings_observer(&self, path: &str, callback: impl Fn() + 'static) -> Subscription {
        debug_assert!(!path.is_empty());
        debug_assert!(self.get_provider(path).is_some());
        let list = {
            let mut observers = self.settings_observers.borrow_mut();
            Rc::clone(observers.entry(path.to_owned()).or_default())
        };
        list.add(move |_: &()| callback())
    }

    /// `GetProvider(path)`: the first provider that serves `path`.
    pub fn get_provider(&self, path: &str) -> Option<&dyn CrosSettingsProvider> {
        self.providers
            .iter()
            .find(|entry| entry.provider.handles_setting(path))
            .map(|entry| entry.provider.as_ref())
    }

    /// Adds a provider, and makes it notify this object of its changes.
    fn add_provider_entry(&mut self, mut provider: Box<dyn CrosSettingsProvider>) -> u64 {
        // Providers that are created outside this class get the callback here.
        let observers = Rc::clone(&self.settings_observers);
        let notify_cb: NotifyObserversCallback =
            Rc::new(move |path: &str| fire_observers(&observers, path));
        provider.set_notify_observers_callback(Some(notify_cb));
        let id = self.next_provider_id;
        self.next_provider_id += 1;
        self.providers.push(ProviderEntry { id, provider });
        id
    }
}

impl Drop for CrosSettings {
    /// The destructor of the C++ class: clears the per-thread instance.
    fn drop(&mut self) {
        INITIALIZED.with(|initialized| initialized.set(false));
    }
}

/// `FireObservers(path)`: runs the observers of `path`. The borrow of the map
/// ends before they run, so an observer may add or remove observers.
fn fire_observers(observers: &SettingsObservers, path: &str) {
    let list = observers.borrow().get(path).cloned();
    if let Some(list) = list {
        list.notify(&());
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;
    use crate::cros_settings_names::{K_ACCOUNTS_PREF_USERS, K_SYSTEM_TIMEZONE};
    use crate::cros_settings_provider::CrosSettingsProviderBase;

    /// A provider that serves the values it is given, for the `cros.` paths.
    struct MapProvider {
        base: CrosSettingsProviderBase,
        values: BTreeMap<String, Value>,
    }

    impl MapProvider {
        fn new(values: &[(&str, Value)]) -> Self {
            Self {
                base: CrosSettingsProviderBase::default(),
                values: values
                    .iter()
                    .map(|(path, value)| ((*path).to_owned(), value.clone()))
                    .collect(),
            }
        }
    }

    impl CrosSettingsProvider for MapProvider {
        fn base(&self) -> &CrosSettingsProviderBase {
            &self.base
        }

        fn base_mut(&mut self) -> &mut CrosSettingsProviderBase {
            &mut self.base
        }

        fn get(&self, path: &str) -> Option<&Value> {
            self.values.get(path)
        }

        fn prepare_trusted_values(
            &mut self,
            _callback: &mut Option<Box<dyn FnOnce()>>,
        ) -> TrustedStatus {
            TrustedStatus::Trusted
        }

        fn handles_setting(&self, path: &str) -> bool {
            self.values.contains_key(path)
        }
    }

    fn list(entries: &[&str]) -> List {
        entries
            .iter()
            .map(|entry| Value::String((*entry).to_owned()))
            .collect()
    }

    fn command_line() -> CommandLine {
        CommandLine::from_argv(["chrome"])
    }

    #[test]
    fn prefix_and_initialization() {
        assert!(CrosSettings::is_cros_settings("cros.system.timezone"));
        assert!(!CrosSettings::is_cros_settings("browser.startup"));
        assert!(!CrosSettings::is_initialized());
        {
            let _settings = CrosSettings::new(command_line());
            assert!(CrosSettings::is_initialized());
        }
        assert!(!CrosSettings::is_initialized());
    }

    #[test]
    #[should_panic(expected = "CrosSettings already exists")]
    fn second_instance_on_a_thread_panics() {
        let _first = CrosSettings::new(command_line());
        let _second = CrosSettings::new(command_line());
    }

    #[test]
    fn typed_getters_return_matching_types_only() {
        let mut settings = CrosSettings::new(command_line());
        settings.add_settings_provider(Box::new(MapProvider::new(&[
            ("cros.flag.bool", Value::Bool(true)),
            ("cros.flag.int", Value::Int(7)),
            ("cros.flag.double", Value::Double(1.5)),
            ("cros.flag.whole", Value::Int(3)),
            ("cros.flag.text", Value::String("x".to_owned())),
        ])));
        assert_eq!(settings.get_boolean("cros.flag.bool"), Some(true));
        assert_eq!(settings.get_boolean("cros.flag.int"), None);
        assert_eq!(settings.get_integer("cros.flag.int"), Some(7));
        assert_eq!(settings.get_integer("cros.flag.bool"), None);
        assert_eq!(settings.get_double("cros.flag.double"), Some(1.5));
        assert_eq!(settings.get_double("cros.flag.whole"), Some(3.0));
        assert_eq!(settings.get_string("cros.flag.text").as_deref(), Some("x"));
        assert_eq!(settings.get_string("cros.flag.int"), None);
    }

    #[test]
    #[should_panic(expected = "cros.missing preference was not found")]
    fn get_pref_without_provider_panics() {
        let settings = CrosSettings::new(command_line());
        let _ = settings.get_pref("cros.missing");
    }

    #[test]
    fn first_provider_that_handles_a_path_serves_it() {
        let mut settings = CrosSettings::new(command_line());
        settings.add_settings_provider(Box::new(MapProvider::new(&[("cros.a", Value::Int(1))])));
        settings.add_settings_provider(Box::new(MapProvider::new(&[("cros.a", Value::Int(2))])));
        assert_eq!(settings.get_integer("cros.a"), Some(1));
    }

    #[test]
    fn find_email_exact_and_wildcard() {
        let entries = list(&["*@example.com", "bob@example.com"]);
        let mut wildcard = false;
        assert!(CrosSettings::find_email_in_list(
            &entries,
            "alice@example.com",
            Some(&mut wildcard)
        ));
        assert!(wildcard);

        let mut wildcard = true;
        assert!(CrosSettings::find_email_in_list(
            &entries,
            "bob@example.com",
            Some(&mut wildcard)
        ));
        assert!(!wildcard, "an exact match leaves the wildcard flag false");

        let mut wildcard = true;
        assert!(!CrosSettings::find_email_in_list(
            &entries,
            "carol@other.org",
            Some(&mut wildcard)
        ));
        assert!(!wildcard);
    }

    #[test]
    fn find_email_at_path_without_list_is_false() {
        let mut settings = CrosSettings::new(command_line());
        settings.add_settings_provider(Box::new(MapProvider::new(&[(
            K_ACCOUNTS_PREF_USERS,
            Value::String("not a list".to_owned()),
        )])));
        let mut wildcard = true;
        assert!(!settings.find_email_in_list_at_path(
            K_ACCOUNTS_PREF_USERS,
            "a@example.com",
            Some(&mut wildcard)
        ));
        assert!(!wildcard);
    }

    #[test]
    fn allowlist_accepts_new_users_listed_users_and_child_accounts() {
        let mut settings = CrosSettings::new(command_line());
        settings.add_settings_provider(Box::new(MapProvider::new(&[
            (K_ACCOUNTS_PREF_ALLOW_NEW_USER, Value::Bool(false)),
            (K_ACCOUNTS_PREF_USERS, Value::List(list(&["*@example.com"]))),
            (
                K_ACCOUNTS_PREF_FAMILY_LINK_ACCOUNTS_ALLOWED,
                Value::Bool(true),
            ),
        ])));
        assert!(settings.is_user_allowlisted("dana@example.com", None, None));
        assert!(!settings.is_user_allowlisted("dana@other.org", None, None));
        assert!(settings.is_user_allowlisted("dana@other.org", None, Some(UserType::Child)));
        assert!(!settings.is_user_allowlisted("dana@other.org", None, Some(UserType::Regular)));
    }

    #[test]
    fn allow_new_user_setting_admits_everyone() {
        let mut settings = CrosSettings::new(command_line());
        settings.add_settings_provider(Box::new(MapProvider::new(&[(
            K_ACCOUNTS_PREF_ALLOW_NEW_USER,
            Value::Bool(true),
        )])));
        let mut wildcard = true;
        assert!(settings.is_user_allowlisted("x@y.z", Some(&mut wildcard), None));
    }

    #[test]
    fn observers_run_when_the_provider_notifies() {
        let mut settings = CrosSettings::new(command_line());
        let provider = MapProvider::new(&[(K_SYSTEM_TIMEZONE, Value::Bool(true))]);
        settings.add_settings_provider(Box::new(provider));
        let count = Rc::new(RefCell::new(0));
        let counter = Rc::clone(&count);
        let subscription = settings.add_settings_observer(K_SYSTEM_TIMEZONE, move || {
            *counter.borrow_mut() += 1;
        });
        // The provider reports a change through the callback that
        // `add_settings_provider` gave it.
        let provider_ref = settings
            .get_provider(K_SYSTEM_TIMEZONE)
            .expect("the provider serves the path");
        provider_ref.notify_observers(K_SYSTEM_TIMEZONE);
        assert_eq!(*count.borrow(), 1);
        drop(subscription);
        provider_ref.notify_observers(K_SYSTEM_TIMEZONE);
        assert_eq!(*count.borrow(), 1);
    }

    #[test]
    fn remove_provider_returns_it_and_supervised_provider_is_tracked() {
        let mut settings = CrosSettings::new(command_line());
        settings.set_supervised_user_cros_settings_provider(Box::new(MapProvider::new(&[(
            "cros.child",
            Value::Int(1),
        )])));
        assert!(settings.supervised_user_cros_settings_provider().is_some());
        let provider = settings
            .get_provider("cros.child")
            .map(|provider| std::ptr::from_ref(provider).cast::<()>())
            .expect("the supervised provider serves its path");
        let removed = settings.remove_settings_provider(provider);
        assert!(removed.is_some());
        assert!(settings.get_provider("cros.child").is_none());
        assert!(settings.supervised_user_cros_settings_provider().is_none());
    }
}
