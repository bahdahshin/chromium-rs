// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/data_model/payments/autofill_wallet_usage_data.h`
//! and `.cc`.

use url_s3::origin::Origin;

/// The unique identifier of the virtual card usage data. Generated in the Chrome
/// Sync server and used as a table key in the Autofill table.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UsageDataId(pub String);

/// The unique identifier of the actual card that the virtual card is linked to.
/// Generated in the Payments server.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct InstrumentId(pub i64);

/// Usage data information related to a virtual card.
#[derive(Clone, Debug)]
pub struct VirtualCardUsageData {
    usage_data_id: UsageDataId,
    instrument_id: InstrumentId,
    virtual_card_last_four: String,
    // The origin of the merchant url the virtual card was retrieved on. May not
    // be set if accessed from an Android application. Example:
    // https://www.walmart.com.
    merchant_origin: Origin,
}

impl PartialEq for VirtualCardUsageData {
    /// `operator==`: two virtual card usages are equal if their usage data IDs
    /// are equal.
    fn eq(&self, other: &Self) -> bool {
        self.usage_data_id == other.usage_data_id
    }
}

impl VirtualCardUsageData {
    /// The constructor.
    pub fn new(
        usage_data_id: UsageDataId,
        instrument_id: InstrumentId,
        virtual_card_last_four: String,
        merchant_origin: Origin,
    ) -> Self {
        Self {
            usage_data_id,
            instrument_id,
            virtual_card_last_four,
            merchant_origin,
        }
    }

    /// `instrument_id()`.
    pub fn instrument_id(&self) -> InstrumentId {
        self.instrument_id
    }

    /// `usage_data_id()`.
    pub fn usage_data_id(&self) -> &UsageDataId {
        &self.usage_data_id
    }

    /// `virtual_card_last_four()`.
    pub fn virtual_card_last_four(&self) -> &str {
        &self.virtual_card_last_four
    }

    /// `merchant_origin()`.
    pub fn merchant_origin(&self) -> &Origin {
        &self.merchant_origin
    }
}

/// The type of payment that the usage data is linked to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UsageDataType {
    /// Default value, should not be used.
    #[default]
    Unknown = 0,
    /// Usage data is linked to a virtual card.
    VirtualCard = 1,
}

/// Usage information about a payment method on a merchant website or app.
/// Wallet highlights that this class is only relevant to payment data.
#[derive(Clone, Debug, PartialEq)]
pub struct AutofillWalletUsageData {
    usage_data_type: UsageDataType,
    // Only set if the usage data originates from a virtual card.
    virtual_card_usage_data: VirtualCardUsageData,
}

impl AutofillWalletUsageData {
    /// `ForVirtualCard()`.
    pub fn for_virtual_card(virtual_card_usage_data: VirtualCardUsageData) -> Self {
        Self {
            usage_data_type: UsageDataType::VirtualCard,
            virtual_card_usage_data,
        }
    }

    /// `virtual_card_usage_data()`.
    pub fn virtual_card_usage_data(&self) -> &VirtualCardUsageData {
        &self.virtual_card_usage_data
    }

    /// `usage_data_type()`.
    pub fn usage_data_type(&self) -> UsageDataType {
        self.usage_data_type
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usage(id: &str) -> VirtualCardUsageData {
        VirtualCardUsageData::new(
            UsageDataId(id.to_string()),
            InstrumentId(7),
            "1234".to_string(),
            Origin::new(),
        )
    }

    #[test]
    fn virtual_card_usages_compare_by_usage_data_id() {
        let a = usage("id");
        let b = VirtualCardUsageData::new(
            UsageDataId("id".to_string()),
            InstrumentId(8),
            "5678".to_string(),
            Origin::new(),
        );
        assert!(a == b);
        assert!(a != usage("other"));
    }

    #[test]
    fn for_virtual_card_sets_the_type_and_the_data() {
        let data = AutofillWalletUsageData::for_virtual_card(usage("id"));
        assert_eq!(data.usage_data_type(), UsageDataType::VirtualCard);
        assert_eq!(
            data.virtual_card_usage_data().instrument_id(),
            InstrumentId(7)
        );
        assert_eq!(
            data.virtual_card_usage_data().virtual_card_last_four(),
            "1234"
        );
    }
}
