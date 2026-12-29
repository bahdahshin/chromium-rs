// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/quota/quota_client_type.h`.
//!
//! `base::EnumSet` is a `BTreeSet` here. It iterates in the order of the values,
//! as the C++ set does.

use std::collections::BTreeSet;

/// `storage::QuotaClientType`: the kinds of storage that quota counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum QuotaClientType {
    FileSystem = 1,
    IndexedDatabase = 2,
    ServiceWorkerCache = 3,
    ServiceWorker = 4,
    BackgroundFetch = 5,
}

impl QuotaClientType {
    /// `kMinValue`: the first kind.
    pub const MIN_VALUE: QuotaClientType = QuotaClientType::FileSystem;

    /// `kMaxValue`: the last kind.
    pub const MAX_VALUE: QuotaClientType = QuotaClientType::BackgroundFetch;
}

/// `storage::QuotaClientTypes`: a set of kinds.
pub type QuotaClientTypes = BTreeSet<QuotaClientType>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn min_and_max_are_the_first_and_last_values() {
        assert_eq!(QuotaClientType::MIN_VALUE as i32, 1);
        assert_eq!(QuotaClientType::MAX_VALUE as i32, 5);
        let all = [
            QuotaClientType::FileSystem,
            QuotaClientType::IndexedDatabase,
            QuotaClientType::ServiceWorkerCache,
            QuotaClientType::ServiceWorker,
            QuotaClientType::BackgroundFetch,
        ];
        assert_eq!(all.first(), Some(&QuotaClientType::MIN_VALUE));
        assert_eq!(all.last(), Some(&QuotaClientType::MAX_VALUE));
    }

    #[test]
    fn set_iterates_in_order() {
        let set: QuotaClientTypes = [
            QuotaClientType::BackgroundFetch,
            QuotaClientType::FileSystem,
        ]
        .into_iter()
        .collect();
        assert_eq!(
            set.into_iter().collect::<Vec<_>>(),
            [
                QuotaClientType::FileSystem,
                QuotaClientType::BackgroundFetch
            ]
        );
    }
}
