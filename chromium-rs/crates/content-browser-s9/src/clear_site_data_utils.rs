// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/clear_site_data_utils.h`.
//!
//! The header declares the function `content::ClearSiteData`, whose definition
//! is not in the source tree (there is no `clear_site_data_utils.cc`). That
//! function is not ported here.

use std::collections::BTreeSet;

/// `content::ClearSiteDataType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ClearSiteDataType {
    /// `kUndefined`: not a type that can be cleared. It is not in
    /// [`ClearSiteDataTypeSet`].
    Undefined,
    /// `kCookies`.
    Cookies,
    /// `kStorage`.
    Storage,
    /// `kCache`.
    Cache,
    /// `kClientHints`.
    ClientHints,
    /// `kPrefetchCache`.
    PrefetchCache,
    /// `kPrerenderCache`.
    PrerenderCache,
}

/// `content::ClearSiteDataTypeSet`: `base::EnumSet` from `kCookies` to
/// `kPrerenderCache`. The set holds the types in their order.
pub type ClearSiteDataTypeSet = BTreeSet<ClearSiteDataType>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_enum_has_the_values_of_the_header_in_order() {
        let all = [
            ClearSiteDataType::Undefined,
            ClearSiteDataType::Cookies,
            ClearSiteDataType::Storage,
            ClearSiteDataType::Cache,
            ClearSiteDataType::ClientHints,
            ClearSiteDataType::PrefetchCache,
            ClearSiteDataType::PrerenderCache,
        ];
        for pair in all.windows(2) {
            assert!(pair[0] < pair[1]);
        }
        assert_eq!(all.len(), 7);
    }

    #[test]
    fn the_set_keeps_the_types_once_in_order() {
        let set: ClearSiteDataTypeSet = [
            ClearSiteDataType::Cache,
            ClearSiteDataType::Cookies,
            ClearSiteDataType::Cache,
        ]
        .into_iter()
        .collect();
        assert_eq!(
            set.into_iter().collect::<Vec<_>>(),
            vec![ClearSiteDataType::Cookies, ClearSiteDataType::Cache]
        );
    }
}
