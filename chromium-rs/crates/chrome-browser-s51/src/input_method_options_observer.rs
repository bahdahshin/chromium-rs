// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/input_method/input_method_options_observer.h`
//! and `.cc`.
//!
//! Observes the changes to the input method options page. The callback of
//! [`InputMethodOptionsObserver::observe`] runs whenever the preference of the
//! input method specific settings changes.

use std::rc::Rc;

use ash_constants_s2::ash_pref_names::LANGUAGE_INPUT_METHOD_SPECIFIC_SETTINGS;
use components_prefs_s2::pref_change_registrar::{NamedChangeCallback, PrefChangeRegistrar};
use components_prefs_s2::pref_service::PrefService;

/// `InputMethodOptionsObserver::OnInputMethodOptionsChanged`: a callback that
/// takes the path of the changed preference.
pub type OnInputMethodOptionsChanged = NamedChangeCallback;

/// Observes the input method options preference.
pub struct InputMethodOptionsObserver {
    // Listens for changes on a slice of pref values.
    pref_change_registrar: PrefChangeRegistrar,
}

impl InputMethodOptionsObserver {
    /// `InputMethodOptionsObserver(PrefService* prefs)`. The service must
    /// outlive this observer.
    pub fn new(prefs: &Rc<PrefService>) -> Self {
        let pref_change_registrar = PrefChangeRegistrar::default();
        pref_change_registrar.init(prefs);
        Self {
            pref_change_registrar,
        }
    }

    /// `Observe`: starts observing the input method options page. Dropping the
    /// observer stops it, as in the C++ destructor of the registrar.
    pub fn observe(&self, callback: OnInputMethodOptionsChanged) {
        self.pref_change_registrar
            .add(LANGUAGE_INPUT_METHOD_SPECIFIC_SETTINGS, callback);
    }
}

#[cfg(test)]
#[path = "input_method_options_observer_tests.rs"]
mod tests;
