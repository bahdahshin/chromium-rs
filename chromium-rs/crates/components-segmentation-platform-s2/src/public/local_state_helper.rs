// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/public/local_state_helper.h`.

use std::rc::Rc;

use chromium_base::time::Time;
use components_prefs_s2::pref_service::PrefService;

/// `LocalStateHelper`: keeps track of pref entries of the browser local state.
///
/// `GetInstance()` is defined in a file that is not in this slice. The
/// embedder keeps the one instance.
pub trait LocalStateHelper {
    /// Sets the local state that this helper uses. It must be called before the
    /// other methods.
    fn initialize(&mut self, local_state: Rc<PrefService>);

    /// Sets the time of the pref `pref_name` in the local state.
    fn set_pref_time(&mut self, pref_name: &str, time: Time);

    /// Returns the time of the pref `pref_name` in the local state.
    fn get_pref_time(&self, pref_name: &str) -> Time;

    /// Returns the local state, or `None` before `initialize`.
    fn get_local_state_prefs(&self) -> Option<Rc<PrefService>>;
}
