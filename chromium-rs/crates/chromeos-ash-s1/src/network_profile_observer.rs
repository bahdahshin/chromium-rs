// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/network/network_profile_observer.h`.

use crate::network_profile::NetworkProfile;

/// `ash::NetworkProfileObserver`.
pub trait NetworkProfileObserver {
    fn on_profile_added(&self, profile: &NetworkProfile);

    fn on_profile_removed(&self, profile: &NetworkProfile);
}
