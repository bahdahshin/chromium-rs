// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/network/network_profile.h` and `.cc`.

/// `ash::NetworkProfile::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileType {
    /// Shared by all users on the device.
    Shared,
    /// Not visible to other users.
    User,
}

/// `ash::NetworkProfile`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkProfile {
    pub path: String,
    /// Only set for user profiles.
    pub userhash: String,
}

impl NetworkProfile {
    /// The constructor.
    pub fn new(profile_path: &str, user_hash: &str) -> Self {
        Self {
            path: profile_path.to_string(),
            userhash: user_hash.to_string(),
        }
    }

    /// `NetworkProfile::type`. A profile without a user hash is shared.
    pub fn profile_type(&self) -> ProfileType {
        if self.userhash.is_empty() {
            ProfileType::Shared
        } else {
            ProfileType::User
        }
    }

    /// `NetworkProfile::ToDebugString`.
    pub fn to_debug_string(&self) -> String {
        match self.profile_type() {
            ProfileType::Shared => format!("NetworkProfile(SHARED, {})", self.path),
            ProfileType::User => format!("NetworkProfile(USER, {}, {})", self.path, self.userhash),
        }
    }
}
