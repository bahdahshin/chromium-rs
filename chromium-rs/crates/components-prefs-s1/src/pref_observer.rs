// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `PrefObserver`, from `components/prefs/pref_observer.h`.

use std::any::Any;

/// Observes a `PrefService`. The service is passed as `&dyn Any` because
/// `PrefService` is ported in `components-prefs-s2`, which depends on this
/// crate. Implementations downcast it there.
pub trait PrefObserver {
    /// Called before the service is destroyed. The observer must stop using
    /// the service.
    fn on_service_destroyed(&self, service: &dyn Any);

    /// Called when the value of the preference `pref_name` changes.
    fn on_preference_changed(&self, service: &dyn Any, pref_name: &str);
}
