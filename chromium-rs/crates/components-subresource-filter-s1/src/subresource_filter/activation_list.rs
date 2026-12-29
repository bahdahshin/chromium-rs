// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/subresource_filter/core/common/activation_list.h` and
//! `.cc`.

use std::fmt;

/// `ActivationList`. The variants are in the order of the C++ values, which are
/// 0, 2, 4 and 5. The numbers themselves are not kept, see the crate notes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ActivationList {
    #[default]
    None,
    // SOCIAL_ENG_ADS_INTERSTITIAL = 1, (deprecated)
    PhishingInterstitial,
    // SUBRESOURCE_FILTER = 3, (deprecated)
    /// Site violates the better ads standard.
    BetterAds,
    Abusive,
}

impl ActivationList {
    /// `ActivationList::LAST`: the last value, so new values update it.
    pub const LAST: Self = Self::Abusive;
}

/// `operator<<` for logging. Writes the name of the value.
impl fmt::Display for ActivationList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::None => "NONE",
            Self::PhishingInterstitial => "PHISHING_INTERSTITIAL",
            Self::BetterAds => "BETTER_ADS",
            Self::Abusive => "ABUSIVE",
        };
        f.write_str(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_for_logging() {
        assert_eq!("NONE", ActivationList::None.to_string());
        assert_eq!(
            "PHISHING_INTERSTITIAL",
            ActivationList::PhishingInterstitial.to_string()
        );
        assert_eq!("BETTER_ADS", ActivationList::BetterAds.to_string());
        assert_eq!("ABUSIVE", ActivationList::Abusive.to_string());
        assert_eq!(ActivationList::Abusive, ActivationList::LAST);
    }
}
