// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/configure_reason.h`.

/// Why the client asks the server for a configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ConfigureReason {
    /// We should never be here during an actual configure. This is for setting
    /// default values.
    Unknown = 0,
    /// The user opted to sync a different set of datatypes.
    Reconfiguration = 1,
    /// The client is being asked to migrate.
    Migration = 2,
    /// Setting up sync downloads the Nigori data, and then the initial data once
    /// the user selects types.
    NewClient = 3,
    /// An existing client restarted sync, such as at profile startup, or after a
    /// persistent auth error was fixed.
    ExistingClientRestart = 4,
    /// Encrypted types were enabled or disabled after cryptographer errors or
    /// their resolutions.
    Crypto = 5,
    /// A programmatic type enable or disable, such as when an error is
    /// encountered or resolved.
    Programmatic = 6,
}

impl ConfigureReason {
    /// The largest value, for histograms.
    pub const MAX_VALUE: Self = Self::Programmatic;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_cpp_enum() {
        assert_eq!(0, ConfigureReason::Unknown as i32);
        assert_eq!(6, ConfigureReason::MAX_VALUE as i32);
    }
}
