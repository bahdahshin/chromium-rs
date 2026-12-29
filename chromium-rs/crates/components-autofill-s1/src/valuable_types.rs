// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/data_model/valuables/valuable_types.{h,cc}`.

use chromium_base::time::Time;

/// `ValuableId`: the id of a valuable coming from Google Wallet.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ValuableId(pub String);

/// `ValuableMetadata`: a loyalty card's metadata, stored in the
/// `valuables_metadata` table. The fields are compared in this order, as the
/// C++ defaulted `operator<=>`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ValuableMetadata {
    pub valuable_id: ValuableId,
    pub use_date: Time,
    pub use_count: i64,
}

impl ValuableMetadata {
    /// The C++ constructor.
    pub fn new(valuable_id: ValuableId, use_date: Time, use_count: i64) -> Self {
        Self {
            valuable_id,
            use_date,
            use_count,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;

    use crate::autofill_clock::system_time_now;

    #[test]
    fn verify_members() {
        let id = ValuableId("123".to_owned());
        let use_date = system_time_now();
        let use_count = 5;
        let metadata = ValuableMetadata::new(id.clone(), use_date, use_count);
        assert_eq!(metadata, ValuableMetadata::new(id, use_date, use_count));
    }

    #[test]
    fn equality() {
        let id = ValuableId("123".to_owned());
        let use_date = system_time_now();
        let use_count = 5;
        let metadata = ValuableMetadata::new(id.clone(), use_date, use_count);
        let metadata_copy = ValuableMetadata::new(id.clone(), use_date, use_count);
        let metadata_diff_id =
            ValuableMetadata::new(ValuableId("456".to_owned()), use_date, use_count);
        let metadata_diff_date =
            ValuableMetadata::new(id.clone(), use_date + TimeDelta::from_secs(1), use_count);
        let metadata_diff_count = ValuableMetadata::new(id, use_date, use_count + 1);
        assert_eq!(metadata, metadata_copy);
        assert_ne!(metadata, metadata_diff_id);
        assert_ne!(metadata, metadata_diff_date);
        assert_ne!(metadata, metadata_diff_count);
    }
}
