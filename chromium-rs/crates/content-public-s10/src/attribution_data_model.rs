// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/attribution_data_model.h` and its `.cc`.

use std::collections::BTreeSet;

use url_s3::origin::Origin;

/// `AttributionDataModel::DataKey`: the key of the attribution data of one
/// reporting origin. Ordered by the reporting origin.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DataKey {
    reporting_origin: Origin,
}

impl DataKey {
    /// `DataKey(url::Origin reporting_origin)`. The origin must not be opaque.
    pub fn new(reporting_origin: Origin) -> Self {
        debug_assert!(!reporting_origin.opaque());
        Self { reporting_origin }
    }

    /// `reporting_origin()`.
    pub fn reporting_origin(&self) -> &Origin {
        &self.reporting_origin
    }
}

/// `content::AttributionDataModel`: the interface of the store of attribution
/// data. The callbacks are run by the implementation, in the order the
/// implementation finishes.
pub trait AttributionDataModel {
    /// `GetAllDataKeys`: calls `callback` with the set of all keys.
    fn get_all_data_keys(&mut self, callback: Box<dyn FnOnce(BTreeSet<DataKey>)>);

    /// `RemoveAttributionDataByDataKey`: removes the data of `data_key`, then
    /// calls `callback`.
    fn remove_attribution_data_by_data_key(
        &mut self,
        data_key: &DataKey,
        callback: Box<dyn FnOnce()>,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin(host: &[u8]) -> Origin {
        Origin::create_from_normalized_tuple(b"https".to_vec(), host.to_vec(), 443)
    }

    #[test]
    fn data_keys_are_ordered_by_reporting_origin() {
        let a = DataKey::new(origin(b"a.test"));
        let b = DataKey::new(origin(b"b.test"));
        assert!(a < b);
        assert!(!(b < a));
        assert_eq!(a, DataKey::new(origin(b"a.test")));
        assert_ne!(a, b);
        assert_eq!(a.reporting_origin(), &origin(b"a.test"));
    }

    #[test]
    fn sorted_data_keys_drop_duplicates() {
        let mut keys = vec![
            DataKey::new(origin(b"b.test")),
            DataKey::new(origin(b"a.test")),
            DataKey::new(origin(b"a.test")),
        ];
        keys.sort();
        keys.dedup();
        let hosts: Vec<&Origin> = keys.iter().map(|k| k.reporting_origin()).collect();
        assert_eq!(hosts, vec![&origin(b"a.test"), &origin(b"b.test")]);
    }
}
