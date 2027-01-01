// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/wallet/core/browser/data_models/wallet_pass.h` and `.cc`.

use crate::boarding_pass::BoardingPass;
use crate::wallet_barcode::WalletBarcode;
use chromium_base::time::Time;

/// `wallet::PassCategory`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PassCategory {
    #[default]
    Unspecified = 0,
    LoyaltyCard = 1,
    EventPass = 2,
    TransitTicket = 3,
    BoardingPass = 4,
}

impl PassCategory {
    /// `PassCategory::kMaxValue`, which is `kBoardingPass`.
    pub const MAX_VALUE: PassCategory = PassCategory::BoardingPass;
}

/// `wallet::LoyaltyCard`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoyaltyCard {
    pub plan_name: String,
    pub issuer_name: String,
    pub member_id: String,
    /// The detected barcode.
    pub barcode: Option<WalletBarcode>,
}

/// `wallet::EventPass`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EventPass {
    pub event_name: String,
    pub event_start_time: Time,
    pub event_end_time: Time,
    pub seat: String,
    pub row: String,
    pub section: String,
    pub gate: String,
    pub venue: String,
    pub address: String,
    pub owner_name: String,
    pub issuer_name: String,
    /// The detected barcode.
    pub barcode: Option<WalletBarcode>,
}

/// `wallet::TransitTicket`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TransitTicket {
    pub issuer_name: String,
    pub card_number: String,
    pub date_of_expiry: Time,
    pub card_verification_code: String,
    pub owner_name: String,
    pub agency_name: String,
    pub vehicle_number: String,
    pub seat_number: String,
    pub carriage_number: String,
    pub platform: String,
    pub ticket_type: String,
    pub validity_period: String,
    pub origin: String,
    pub destination: String,
    pub travel_time: Time,
    /// The detected barcode.
    pub barcode: Option<WalletBarcode>,
}

/// The data of a `WalletPass`: the `std::variant` of the four pass types. The
/// default is a loyalty card, the first alternative.
#[derive(Clone, Debug, PartialEq)]
pub enum PassData {
    LoyaltyCard(LoyaltyCard),
    EventPass(EventPass),
    BoardingPass(BoardingPass),
    TransitTicket(TransitTicket),
}

impl Default for PassData {
    fn default() -> Self {
        PassData::LoyaltyCard(LoyaltyCard::default())
    }
}

/// `wallet::WalletPass`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WalletPass {
    /// The id of the Wallet pass. It should only be `None` for save pass
    /// requests.
    pub id: Option<String>,
    pub pass_data: PassData,
}

impl WalletPass {
    /// `WalletPass::GetPassCategory`: the category of the pass data.
    pub fn get_pass_category(&self) -> PassCategory {
        match &self.pass_data {
            PassData::LoyaltyCard(_) => PassCategory::LoyaltyCard,
            PassData::EventPass(_) => PassCategory::EventPass,
            PassData::TransitTicket(_) => PassCategory::TransitTicket,
            PassData::BoardingPass(_) => PassCategory::BoardingPass,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_model_utils::pass_category_to_string;

    #[test]
    fn pass_category_to_string_cases() {
        assert_eq!(
            pass_category_to_string(PassCategory::LoyaltyCard),
            "LoyaltyCard"
        );
        assert_eq!(
            pass_category_to_string(PassCategory::EventPass),
            "EventPass"
        );
        assert_eq!(
            pass_category_to_string(PassCategory::TransitTicket),
            "TransitTicket"
        );
        assert_eq!(
            pass_category_to_string(PassCategory::BoardingPass),
            "BoardingPass"
        );
        assert_eq!(
            pass_category_to_string(PassCategory::Unspecified),
            "Unspecified"
        );
    }

    #[test]
    fn get_pass_category() {
        let mut pass = WalletPass {
            pass_data: PassData::LoyaltyCard(LoyaltyCard::default()),
            ..WalletPass::default()
        };
        assert_eq!(pass.get_pass_category(), PassCategory::LoyaltyCard);

        pass.pass_data = PassData::EventPass(EventPass::default());
        assert_eq!(pass.get_pass_category(), PassCategory::EventPass);

        pass.pass_data = PassData::BoardingPass(BoardingPass::default());
        assert_eq!(pass.get_pass_category(), PassCategory::BoardingPass);

        pass.pass_data = PassData::TransitTicket(TransitTicket::default());
        assert_eq!(pass.get_pass_category(), PassCategory::TransitTicket);
    }

    #[test]
    fn default_pass_is_loyalty_card() {
        assert_eq!(
            WalletPass::default().get_pass_category(),
            PassCategory::LoyaltyCard
        );
        assert_eq!(PassCategory::MAX_VALUE, PassCategory::BoardingPass);
    }
}
