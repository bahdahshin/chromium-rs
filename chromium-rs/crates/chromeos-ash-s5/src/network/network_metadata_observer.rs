// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/network/network_metadata_observer.h` and `.cc`.

use chromium_base::value::Dict;

/// Observer for events that affect network metadata. All callbacks are run after
/// the related metadata has been updated. The default methods do nothing, as the
/// C++ ones do.
///
/// `base::CheckedObserver` is not ported. Observers are kept in a
/// [`chromium_base::observers::ObserverList`], which holds them weakly.
pub trait NetworkMetadataObserver {
    /// Called the first time that a network is successfully connected to.
    fn on_first_connection_to_network(&self, _guid: &str) {}

    /// Called after a network configuration and its metadata have been created.
    fn on_network_created(&self, _guid: &str) {}

    /// Called after a network configuration and its metadata have been updated.
    /// `set_properties` is `None` where the C++ passes a null pointer.
    fn on_network_update(&self, _guid: &str, _set_properties: Option<&Dict>) {}
}
