// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/wallet/core/browser/data_models/wallet_pass.h` and
//! `boarding_pass.h`. Only the types are ported. `WalletPass::GetPassCategory`
//! and `BoardingPass::FromBarcode` are defined in `.cc` files that are not in
//! this crate.

use chromium_base::time::Time;

use crate::wallet_barcode::WalletBarcode;

/// `PassCategory`. The order is the order of the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PassCategory {
    Unspecified = 0,
    LoyaltyCard = 1,
    EventPass = 2,
    TransitTicket = 3,
    BoardingPass = 4,
}

impl PassCategory {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::BoardingPass;
}

/// `LoyaltyCard`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoyaltyCard {
    pub plan_name: String,
    pub issuer_name: String,
    pub member_id: String,
    /// The detected barcode.
    pub barcode: Option<WalletBarcode>,
}

/// `EventPass`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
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

/// `TransitTicket`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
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

/// `BoardingPass`, from `boarding_pass.h`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BoardingPass {
    /// The 2-3 character airline designator. e.g. "AC".
    pub airline: String,
    /// The flight number, as a string that can have leading zeros. e.g. "0834".
    pub flight_code: String,
    /// The 3-letter IATA airport code of the origin airport. e.g. "YUL".
    pub origin: String,
    /// The 3-letter IATA airport code of the destination airport. e.g. "FRA".
    pub destination: String,
    /// The date of the flight.
    pub date: Time,
    /// The passenger's name, usually in the format LASTNAME/FIRSTNAME. e.g.
    /// "DESMARAIS/LUC".
    pub passenger_name: String,
    /// The detected barcode.
    pub barcode: Option<WalletBarcode>,
}

/// The `std::variant` of `WalletPass::pass_data`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PassData {
    LoyaltyCard(LoyaltyCard),
    EventPass(EventPass),
    BoardingPass(BoardingPass),
    TransitTicket(TransitTicket),
}

/// `WalletPass`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WalletPass {
    /// The id of the Wallet pass. It is `None` only for save pass requests.
    pub id: Option<String>,
    pub pass_data: PassData,
}
