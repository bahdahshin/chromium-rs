// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/prefs/pref_change_registrar.h` and `.cc`.
//!
//! The registrar is a `PrefObserver` for the service. It is kept as a
//! `Rc<RegistrarState>`, which the service holds, so the service has an
//! observer identity to compare with.
//!
//! The C++ overloads are two functions. `add_closure` takes a callback without
//! arguments (`base::RepeatingClosure`), and `add` takes a callback that gets
//! the name of the preference (`NamedChangeCallback` and
//! `NamedChangeAsViewCallback`, which are the same function here).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use components_prefs_s1::pref_observer::PrefObserver;

use crate::pref_service::PrefService;

/// The callback that a registrar calls with the name of the preference.
pub type NamedChangeCallback = Rc<dyn Fn(&str)>;

/// The state that the service sees as the observer.
struct RegistrarState {
    observers: RefCell<BTreeMap<String, NamedChangeCallback>>,
    service: RefCell<Option<Weak<PrefService>>>,
}

/// `CopyStringView`: a `std::string` with the contents of `view`.
fn copy_string_view(view: &str) -> String {
    view.to_string()
}

impl RegistrarState {
    /// The service, if it is still alive.
    fn service(&self) -> Option<Rc<PrefService>> {
        self.service.borrow().as_ref().and_then(Weak::upgrade)
    }
}

impl PrefObserver for RegistrarState {
    /// `PrefChangeRegistrar::OnServiceDestroyed`: resets the registrar.
    fn on_service_destroyed(&self, _service: &dyn std::any::Any) {
        // The registrar's `Reset` removes its observers from the service. The
        // service is being destroyed, so it cannot be upgraded, and the
        // removal is skipped. The service drops its observer lists itself.
        self.observers.borrow_mut().clear();
        *self.service.borrow_mut() = None;
    }

    /// `PrefChangeRegistrar::OnPreferenceChanged`: calls the callback for
    /// `pref_name`, if there is one.
    fn on_preference_changed(&self, _service: &dyn std::any::Any, pref_name: &str) {
        // Clone the callback out, so that it may change the registrar.
        let callback = self.observers.borrow().get(pref_name).cloned();
        if let Some(callback) = callback {
            let name = copy_string_view(pref_name);
            callback(&name);
        }
    }
}

/// `PrefChangeRegistrar`: observes several preferences of one service, and
/// calls a callback for each change. Removes its observers when dropped.
pub struct PrefChangeRegistrar {
    state: Rc<RegistrarState>,
}

impl Default for PrefChangeRegistrar {
    /// `PrefChangeRegistrar::PrefChangeRegistrar()`: no service yet.
    fn default() -> Self {
        Self {
            state: Rc::new(RegistrarState {
                observers: RefCell::new(BTreeMap::new()),
                service: RefCell::new(None),
            }),
        }
    }
}

impl Drop for PrefChangeRegistrar {
    /// `PrefChangeRegistrar::~PrefChangeRegistrar`.
    fn drop(&mut self) {
        self.remove_all();
    }
}

impl PrefChangeRegistrar {
    /// The observer that is registered with the service.
    fn observer(&self) -> Rc<dyn PrefObserver> {
        self.state.clone()
    }

    /// `PrefChangeRegistrar::Init`: uses `service` from now on.
    ///
    /// # Panics
    ///
    /// Panics if the registrar observes preferences of another service, as
    /// the C++ `DCHECK` says.
    pub fn init(&self, service: &Rc<PrefService>) {
        assert!(
            self.is_empty()
                || self
                    .state
                    .service()
                    .is_some_and(|current| Rc::ptr_eq(&current, service)),
            "Init with another service while observing prefs"
        );
        *self.state.service.borrow_mut() = Some(Rc::downgrade(service));
    }

    /// `PrefChangeRegistrar::Reset`: removes all observers, and forgets the
    /// service.
    pub fn reset(&self) {
        self.remove_all();
        *self.state.service.borrow_mut() = None;
    }

    /// `PrefChangeRegistrar::Add`: calls `observer` with the name of the
    /// preference, when `path` changes.
    ///
    /// # Panics
    ///
    /// Panics if no service was set with `init`, as the C++ `NOTREACHED` says.
    pub fn add(&self, path: &str, observer: NamedChangeCallback) {
        let Some(service) = self.state.service() else {
            panic!("PrefChangeRegistrar::Add needs Init first");
        };
        debug_assert!(
            !self.is_observed(path),
            "Already had pref, \"{path}\", registered."
        );
        service.add_pref_observer(path, self.observer());
        self.state
            .observers
            .borrow_mut()
            .insert(path.to_string(), observer);
    }

    /// `PrefChangeRegistrar::Add` for a callback without arguments:
    /// `base::IgnoreArgs`.
    ///
    /// # Panics
    ///
    /// Panics as [`PrefChangeRegistrar::add`] does.
    pub fn add_closure(&self, path: &str, observer: Rc<dyn Fn()>) {
        self.add(path, Rc::new(move |_| observer()));
    }

    /// `PrefChangeRegistrar::AddMultiple`: the same callback for each path.
    pub fn add_multiple(&self, paths: &[&str], observer: Rc<dyn Fn()>) {
        for path in paths {
            self.add_closure(path, observer.clone());
        }
    }

    /// `PrefChangeRegistrar::Remove`. Removes the observer of `path`.
    pub fn remove(&self, path: &str) {
        debug_assert!(self.is_observed(path));
        self.state.observers.borrow_mut().remove(path);
        if let Some(service) = self.state.service() {
            service.remove_pref_observer(path, &self.observer());
        }
    }

    /// `PrefChangeRegistrar::RemoveAll`.
    pub fn remove_all(&self) {
        let paths: Vec<String> = self.state.observers.borrow().keys().cloned().collect();
        if let Some(service) = self.state.service() {
            let observer = self.observer();
            for path in &paths {
                service.remove_pref_observer(path, &observer);
            }
        }
        self.state.observers.borrow_mut().clear();
    }

    /// `PrefChangeRegistrar::IsEmpty`.
    pub fn is_empty(&self) -> bool {
        self.state.observers.borrow().is_empty()
    }

    /// `PrefChangeRegistrar::IsObserved`.
    pub fn is_observed(&self, pref: &str) -> bool {
        self.state.observers.borrow().contains_key(pref)
    }

    /// `PrefChangeRegistrar::prefs`: the service, or `None` after a reset.
    pub fn prefs(&self) -> Option<Rc<PrefService>> {
        self.state.service()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{make_service, register};
    use chromium_base::value::Value;
    use std::cell::{Cell, RefCell};

    const HOME_PAGE: &str = "homepage";
    const HOME_PAGE_IS_NEW_TAB_PAGE: &str = "homepage_is_newtabpage";
    const APPLICATION_LOCALE: &str = "intl.app_locale";

    fn service_with_prefs(names: &[&str]) -> Rc<PrefService> {
        let (service, _store) = make_service(|registry| {
            for name in names {
                register(registry, name, Value::Int(0));
            }
        });
        service
    }

    fn counter() -> (Rc<Cell<u32>>, Rc<dyn Fn()>) {
        let count = Rc::new(Cell::new(0));
        let inner = count.clone();
        (count, Rc::new(move || inner.set(inner.get() + 1)))
    }

    #[test]
    fn add_and_remove_observe_and_stop_observing_each_pref() {
        let service = service_with_prefs(&["test.pref.1", "test.pref.2"]);
        let registrar = PrefChangeRegistrar::default();
        registrar.init(&service);
        let (count, callback) = counter();
        registrar.add_closure("test.pref.1", callback.clone());
        registrar.add_closure("test.pref.2", callback);
        assert!(!registrar.is_empty());
        service.set_integer("test.pref.1", 1);
        service.set_integer("test.pref.2", 1);
        assert_eq!(2, count.get());
        registrar.remove("test.pref.1");
        registrar.remove("test.pref.2");
        assert!(registrar.is_empty());
        service.set_integer("test.pref.1", 2);
        assert_eq!(2, count.get());
    }

    #[test]
    fn add_multiple_observes_every_path() {
        let service = service_with_prefs(&["test.pref.1", "test.pref.2"]);
        let registrar = PrefChangeRegistrar::default();
        registrar.init(&service);
        let (count, callback) = counter();
        registrar.add_multiple(&["test.pref.1", "test.pref.2"], callback);
        assert!(!registrar.is_empty());
        service.set_integer("test.pref.1", 1);
        service.set_integer("test.pref.2", 1);
        assert_eq!(2, count.get());
        registrar.remove("test.pref.1");
        assert!(!registrar.is_empty());
        registrar.remove("test.pref.2");
        assert!(registrar.is_empty());
    }

    #[test]
    fn dropping_the_registrar_removes_its_observers() {
        let service = service_with_prefs(&["test.pref.1"]);
        let (count, callback) = counter();
        {
            let registrar = PrefChangeRegistrar::default();
            registrar.init(&service);
            registrar.add_closure("test.pref.1", callback);
            assert!(registrar.is_observed("test.pref.1"));
        }
        service.set_integer("test.pref.1", 1);
        assert_eq!(0, count.get());
    }

    #[test]
    fn remove_all_stops_every_observer() {
        let service = service_with_prefs(&["test.pref.1", "test.pref.2"]);
        let registrar = PrefChangeRegistrar::default();
        registrar.init(&service);
        let (count, callback) = counter();
        registrar.add_closure("test.pref.1", callback.clone());
        registrar.add_closure("test.pref.2", callback);
        registrar.remove_all();
        assert!(registrar.is_empty());
        service.set_integer("test.pref.1", 1);
        service.set_integer("test.pref.2", 1);
        assert_eq!(0, count.get());
    }

    #[test]
    fn named_callback_gets_the_name_of_the_changed_pref_only() {
        let (service, _store) = make_service(|registry| {
            register(
                registry,
                HOME_PAGE,
                Value::String("http://google.com".into()),
            );
            register(registry, HOME_PAGE_IS_NEW_TAB_PAGE, Value::Bool(false));
            register(registry, APPLICATION_LOCALE, Value::String(String::new()));
        });
        let registrar = PrefChangeRegistrar::default();
        registrar.init(&service);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let log = seen.clone();
        let callback: NamedChangeCallback = Rc::new(move |name: &str| {
            log.borrow_mut().push(name.to_string());
        });
        registrar.add(HOME_PAGE, callback.clone());
        registrar.add(HOME_PAGE_IS_NEW_TAB_PAGE, callback);
        assert!(registrar.is_observed(HOME_PAGE));
        assert!(registrar.is_observed(HOME_PAGE_IS_NEW_TAB_PAGE));
        assert!(!registrar.is_observed(APPLICATION_LOCALE));

        service.set_string(HOME_PAGE, "http://crbug.com");
        assert_eq!(vec![HOME_PAGE.to_string()], *seen.borrow());
        service.set_boolean(HOME_PAGE_IS_NEW_TAB_PAGE, true);
        assert_eq!(
            vec![HOME_PAGE.to_string(), HOME_PAGE_IS_NEW_TAB_PAGE.to_string()],
            *seen.borrow()
        );
        service.set_string(APPLICATION_LOCALE, "en_US.utf8");
        assert_eq!(2, seen.borrow().len());
    }

    #[test]
    fn a_registrar_without_a_service_is_empty_and_has_no_prefs() {
        let registrar = PrefChangeRegistrar::default();
        assert!(registrar.is_empty());
        assert!(registrar.prefs().is_none());
        registrar.reset();
        assert!(registrar.is_empty());
    }

    #[test]
    fn copy_string_view_copies_the_contents() {
        assert_eq!("abc".to_string(), copy_string_view("abc"));
    }
}
