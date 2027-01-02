// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/font_pref_change_notifier.{h,cc}`.
//!
//! There are more than 1000 font prefs, and several subsystems need to know
//! when one changes. This notifier observes all prefs once, keeps only the
//! font prefs (`webkit.webprefs.fonts.` prefix), and calls the registered
//! callbacks with the full name of the changed pref.
//!
//! Differences from the C++:
//! - Ownership: a [`Registrar`] holds its notifier state through `Rc`/`Weak`,
//!   instead of a raw pointer. Dropping the notifier detaches every registrar,
//!   as the C++ destructor does by calling `Unregister()`.
//! - The `KeyedService` base class is not implemented. The owner drops the
//!   notifier at shutdown.
//! - The registrar list is a `chromium_base::observers::ObserverList`, which
//!   skips the registrars that were removed while a notification was running.
//! - On `on_service_destroyed` the notifier only clears its pointer to the
//!   service. The C++ also removes its observer from the service that is being
//!   destroyed. The Rust callback gets the service as `&dyn Any`, so it cannot
//!   call the removal through the service type.

use std::any::Any;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use cc_base_s3::pref_names_util::WEBKIT_FONT_PREF_PREFIX;
use chromium_base::observers::ObserverList;
use components_prefs_s1::pref_observer::PrefObserver;
use components_prefs_s2::pref_service::PrefService;

/// The callback of a registrar. It gets the full name of the font pref that
/// changed (`base::RepeatingCallback<void(const std::string&)>`).
pub type Callback = Rc<dyn Fn(&str)>;

/// The state that a [`Registrar`] shares with its notifier.
struct RegistrarState {
    /// The notifier the registrar is registered with. `None` when the
    /// registrar is not registered, and after the notifier is dropped.
    notifier: RefCell<Option<Weak<NotifierState>>>,
    callback: RefCell<Option<Callback>>,
}

impl RegistrarState {
    /// Stops the registrar from calling back, as the notifier's destructor
    /// does.
    fn detach(&self) {
        *self.notifier.borrow_mut() = None;
        *self.callback.borrow_mut() = None;
    }
}

/// The state that the notifier and its observer share.
struct NotifierState {
    /// Non-owning pointer to the pref service, cleared when it is destroyed.
    pref_service: RefCell<Option<Weak<PrefService>>>,
    /// The registrars that registered with this notifier.
    registrars: ObserverList<RegistrarState>,
}

/// The `PrefObserver` that the pref service holds. It holds only a `Weak`
/// pointer to the state, so the service does not keep the notifier alive.
struct FontPrefObserver {
    state: Weak<NotifierState>,
}

impl PrefObserver for FontPrefObserver {
    fn on_service_destroyed(&self, _service: &dyn Any) {
        if let Some(state) = self.state.upgrade() {
            *state.pref_service.borrow_mut() = None;
        }
    }

    fn on_preference_changed(&self, _service: &dyn Any, pref_name: &str) {
        if !pref_name.as_bytes().starts_with(WEBKIT_FONT_PREF_PREFIX) {
            return;
        }
        let Some(state) = self.state.upgrade() else {
            return;
        };
        state.registrars.notify(|registrar| {
            // Clone the callback out, so that it may unregister itself.
            let callback = registrar.callback.borrow().clone();
            if let Some(callback) = callback {
                callback(pref_name);
            }
        });
    }
}

/// Watches all font prefs of one pref service. There is one per profile.
pub struct FontPrefChangeNotifier {
    state: Rc<NotifierState>,
    observer: Rc<dyn PrefObserver>,
}

/// Scopes a notification observer. It can have only one callback.
///
/// `FontPrefChangeNotifier::Registrar`. Dropping a registered registrar
/// unregisters it.
#[derive(Default)]
pub struct Registrar {
    state: Option<Rc<RegistrarState>>,
}

impl Registrar {
    /// `Registrar::Registrar()`. Not registered.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Registrar::is_registered()`.
    pub fn is_registered(&self) -> bool {
        self.state
            .as_ref()
            .is_some_and(|state| state.notifier.borrow().is_some())
    }

    /// `Registrar::Register`. Starts watching for changes.
    ///
    /// Panics if the registrar is already registered, as the C++ `CHECK` does.
    pub fn register(&mut self, notifier: &FontPrefChangeNotifier, callback: Callback) {
        assert!(!self.is_registered(), "the registrar is already registered");
        let state = self
            .state
            .get_or_insert_with(|| {
                Rc::new(RegistrarState {
                    notifier: RefCell::new(None),
                    callback: RefCell::new(None),
                })
            })
            .clone();
        *state.notifier.borrow_mut() = Some(Rc::downgrade(&notifier.state));
        *state.callback.borrow_mut() = Some(callback);
        notifier.state.registrars.add(&state);
    }

    /// `Registrar::Unregister`. Stops watching. The registrar must be
    /// registered, as the C++ `CHECK` requires.
    pub fn unregister(&mut self) {
        assert!(self.is_registered(), "the registrar is not registered");
        if let Some(state) = self.state.as_ref() {
            let notifier = state.notifier.borrow().as_ref().and_then(Weak::upgrade);
            if let Some(notifier) = notifier {
                notifier.registrars.remove(state);
            }
            state.detach();
        }
    }
}

impl Drop for Registrar {
    /// `Registrar::~Registrar`.
    fn drop(&mut self) {
        if self.is_registered() {
            self.unregister();
        }
    }
}

impl FontPrefChangeNotifier {
    /// `FontPrefChangeNotifier(PrefService*)`. The pref service must outlive
    /// the notifier.
    pub fn new(pref_service: &Rc<PrefService>) -> Self {
        let state = Rc::new(NotifierState {
            pref_service: RefCell::new(Some(Rc::downgrade(pref_service))),
            registrars: ObserverList::default(),
        });
        let observer: Rc<dyn PrefObserver> = Rc::new(FontPrefObserver {
            state: Rc::downgrade(&state),
        });
        pref_service.add_pref_observer_all_prefs(Rc::clone(&observer));
        Self { state, observer }
    }
}

impl Drop for FontPrefChangeNotifier {
    /// `FontPrefChangeNotifier::~FontPrefChangeNotifier`.
    fn drop(&mut self) {
        let service = self.state.pref_service.borrow_mut().take();
        if let Some(service) = service.as_ref().and_then(Weak::upgrade) {
            service.remove_pref_observer_all_prefs(&self.observer);
        }
        // Tell the registrars to unregister now, so that they do not call
        // back into a dead notifier.
        self.state.registrars.notify(RegistrarState::detach);
    }
}
