// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/safe_browsing/core/browser/web_ui/safe_browsing_local_state_delegate.h`.

use components_prefs_s2::pref_service::PrefService;
use std::rc::Rc;

/// Provides access to local state preferences.
pub trait SafeBrowsingLocalStateDelegate {
    /// Returns the local state preference service, or `None` where the C++
    /// returns a null pointer.
    fn get_local_state(&self) -> Option<Rc<PrefService>>;
}
