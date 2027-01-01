// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/pref_types.h` and `.cc`: the types and scopes of
//! the extension preferences that are stored by name.

/// `PrefType`. The C++ `kExtensionIdList` and `kPermissionSet` entries are
/// commented out there and are not here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrefType {
    Bool,
    String,
    Integer,
    // Get/SetAsX is not implemented in C++ for the following types.
    Gurl,
    List,
    Dictionary,
    Time,
}

/// `PrefScope`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrefScope {
    Profile,
    ExtensionSpecific,
}

/// `PrefMap`: the name, type and scope of a preference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrefMap {
    pub name: &'static str,
    pub pref_type: PrefType,
    pub scope: PrefScope,
}

/// `kCorruptedDisableCount`.
pub const CORRUPTED_DISABLE_COUNT: PrefMap = PrefMap {
    name: "extensions.corrupted_disable_count",
    pref_type: PrefType::Integer,
    scope: PrefScope::Profile,
};

/// `kUserPermissions`.
pub const USER_PERMISSIONS: PrefMap = PrefMap {
    name: "extensions.user_permissions",
    pref_type: PrefType::Dictionary,
    scope: PrefScope::Profile,
};

/// `kUserScriptsWorldsConfiguration`.
pub const USER_SCRIPTS_WORLDS_CONFIGURATION: PrefMap = PrefMap {
    name: "user_scripts_worlds.configuration",
    pref_type: PrefType::Dictionary,
    scope: PrefScope::ExtensionSpecific,
};

/// `kDisableReasonByExtensionId`.
pub const DISABLE_REASON_BY_EXTENSION_ID: PrefMap = PrefMap {
    name: "disable_reason_by_extension_id",
    pref_type: PrefType::String,
    scope: PrefScope::ExtensionSpecific,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pref_maps_have_the_cpp_names_types_and_scopes() {
        assert_eq!(
            CORRUPTED_DISABLE_COUNT.name,
            "extensions.corrupted_disable_count"
        );
        assert_eq!(CORRUPTED_DISABLE_COUNT.pref_type, PrefType::Integer);
        assert_eq!(CORRUPTED_DISABLE_COUNT.scope, PrefScope::Profile);
        assert_eq!(USER_PERMISSIONS.name, "extensions.user_permissions");
        assert_eq!(USER_PERMISSIONS.pref_type, PrefType::Dictionary);
        assert_eq!(USER_PERMISSIONS.scope, PrefScope::Profile);
        assert_eq!(
            USER_SCRIPTS_WORLDS_CONFIGURATION.name,
            "user_scripts_worlds.configuration"
        );
        assert_eq!(
            USER_SCRIPTS_WORLDS_CONFIGURATION.scope,
            PrefScope::ExtensionSpecific
        );
        assert_eq!(
            DISABLE_REASON_BY_EXTENSION_ID.name,
            "disable_reason_by_extension_id"
        );
        assert_eq!(DISABLE_REASON_BY_EXTENSION_ID.pref_type, PrefType::String);
    }
}
