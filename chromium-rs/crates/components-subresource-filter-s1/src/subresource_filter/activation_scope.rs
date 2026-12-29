// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/subresource_filter/core/common/activation_scope.h` and
//! `.cc`.

use std::fmt;

/// `ActivationScope`: the scope of triggering the Safe Browsing Subresource
/// Filter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ActivationScope {
    #[default]
    NoSites,
    /// Allows to activate Safe Browsing Subresource Filter only on web sites from
    /// the Safe Browsing blocklist.
    ActivationList,
    /// Testing only. Allows to send activation signal to the RenderFrame for each
    /// load.
    AllSites,
}

impl ActivationScope {
    /// `ActivationScope::LAST`: the last value, so new values update it.
    pub const LAST: Self = Self::AllSites;
}

/// `operator<<` for logging. Writes the name of the value.
impl fmt::Display for ActivationScope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::NoSites => "NO_SITES",
            Self::AllSites => "ALL_SITES",
            Self::ActivationList => "ACTIVATION_LIST",
        };
        f.write_str(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_for_logging() {
        assert_eq!("NO_SITES", ActivationScope::NoSites.to_string());
        assert_eq!("ALL_SITES", ActivationScope::AllSites.to_string());
        assert_eq!(
            "ACTIVATION_LIST",
            ActivationScope::ActivationList.to_string()
        );
    }
}
