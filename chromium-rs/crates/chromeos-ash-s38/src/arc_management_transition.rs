// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/ash/experiences/arc/session/arc_management_transition.h` and `.cc`.

use std::fmt;

/// The values must be kept in sync with `UpgradeArcContainerRequest.ManagementTransition`
/// in `third_party/cros_system_api/dbus/arc.proto`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ArcManagementTransition {
    /// No transition necessary.
    #[default]
    NoTransition = 0,
    /// Child user is transitioning to a regular account, need to lift
    /// supervision.
    ChildToRegular = 1,
    /// Regular user is transitioning to a child account, need to enable
    /// supervision.
    RegularToChild = 2,
    /// Unmanaged user is transitioning to a managed state, need to enable
    /// management.
    UnmanagedToManaged = 3,
}

impl fmt::Display for ArcManagementTransition {
    /// Writes the name of the value, as `operator<<` does in C++.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::NoTransition => "NO_TRANSITION",
            Self::ChildToRegular => "CHILD_TO_REGULAR",
            Self::RegularToChild => "REGULAR_TO_CHILD",
            Self::UnmanagedToManaged => "UNMANAGED_TO_MANAGED",
        };
        f.write_str(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Tests "<<" operator for ArcManagementTransition type.
    #[test]
    fn enum_type_stream_output() {
        assert_eq!(
            ArcManagementTransition::NoTransition.to_string(),
            "NO_TRANSITION"
        );
        assert_eq!(
            ArcManagementTransition::ChildToRegular.to_string(),
            "CHILD_TO_REGULAR"
        );
        assert_eq!(
            ArcManagementTransition::RegularToChild.to_string(),
            "REGULAR_TO_CHILD"
        );
        assert_eq!(
            ArcManagementTransition::UnmanagedToManaged.to_string(),
            "UNMANAGED_TO_MANAGED"
        );
    }
}
