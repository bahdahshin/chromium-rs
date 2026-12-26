// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/dbus/shill/shill_property_changed_observer.h`.

use chromium_base::value::Value;

/// `ash::ShillPropertyChangedObserver`.
pub trait ShillPropertyChangedObserver {
    /// Called when the Shill property `name` changes to `value`.
    fn on_property_changed(&self, name: &str, value: &Value);
}
