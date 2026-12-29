// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/data_model/payments/payments_metadata.h`
//! and `.cc`.

use crate::usage_history_information::UsageHistoryInformation;
use chromium_base::time::Time;
use components_autofill_s3::autofill_constants::is_autofill_entry_with_use_date_deletable;

/// The metadata of a payments model. It abstracts the data from the metadata.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PaymentsMetadata {
    /// The ID for the model. This should be the guid for local data and
    /// server_id for the server data.
    pub id: String,
    /// The number of times the model has been used.
    pub use_count: usize,
    /// The last time the model was used.
    pub use_date: Time,
    /// Only useful for SERVER_CARDs. The identifier of the billing address for
    /// the card.
    pub billing_address_id: String,
}

impl PaymentsMetadata {
    /// `PaymentsMetadata(const UsageHistoryInformation& model)`. The ID and the
    /// billing address are empty.
    pub fn from_model(model: &UsageHistoryInformation) -> Self {
        Self {
            id: String::new(),
            use_count: model.use_count(),
            use_date: model.use_date(),
            billing_address_id: String::new(),
        }
    }

    /// `IsDeletable()`: whether the metadata has not been used for longer than
    /// the deletion time delta.
    pub fn is_deletable(&self) -> bool {
        is_autofill_entry_with_use_date_deletable(self.use_date)
    }
}

impl std::fmt::Display for PaymentsMetadata {
    /// `operator<<`. The time is printed with its `Debug` form.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} {} {:?} {}",
            self.id, self.use_count, self.use_date, self.billing_address_id
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_model_copies_the_use_count_and_date() {
        let model = UsageHistoryInformation::new(1);
        let metadata = PaymentsMetadata::from_model(&model);
        assert_eq!(metadata.use_count, model.use_count());
        assert_eq!(metadata.use_date, model.use_date());
        assert!(metadata.id.is_empty());
        assert!(metadata.billing_address_id.is_empty());
    }
}
