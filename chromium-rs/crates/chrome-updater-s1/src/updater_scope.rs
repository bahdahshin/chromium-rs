// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/updater_scope.h`.

use std::fmt;

/// `updater::UpdaterScope`: the scope of the service invocation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UpdaterScope {
    /// The updater is running in the logged in user's scope.
    User = 1,
    /// The updater is running in the system's scope.
    System = 2,
}

/// `IsSystemInstall`.
pub const fn is_system_install(scope: UpdaterScope) -> bool {
    matches!(scope, UpdaterScope::System)
}

/// `UpdaterScopeToString`.
pub fn updater_scope_to_string(scope: UpdaterScope) -> String {
    match scope {
        UpdaterScope::User => "User".to_string(),
        UpdaterScope::System => "System".to_string(),
    }
}

/// `operator<<(std::ostream&, UpdaterScope)`: writes the name of the scope.
impl fmt::Display for UpdaterScope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&updater_scope_to_string(*self))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_names_and_install_kind() {
        assert_eq!(updater_scope_to_string(UpdaterScope::User), "User");
        assert_eq!(updater_scope_to_string(UpdaterScope::System), "System");
        assert_eq!(UpdaterScope::System.to_string(), "System");
        assert!(is_system_install(UpdaterScope::System));
        assert!(!is_system_install(UpdaterScope::User));
    }
}
