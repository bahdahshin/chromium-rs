// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/data_model/payments/payment_instrument.h`
//! and `.cc`.

use crate::dense_set::{DenseEnum, DenseSet};
use url_s2::gurl::GURL;

/// `PaymentInstrument::PaymentRail`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PaymentRail {
    Unknown = 0,
    Pix = 1,
    PaymentHyperlink = 2,
    CardNumber = 3,
}

impl PaymentRail {
    /// `PaymentRail::kMaxValue`.
    pub const MAX_VALUE: PaymentRail = PaymentRail::CardNumber;
}

impl DenseEnum for PaymentRail {
    const MAX: i128 = PaymentRail::MAX_VALUE as i128;
    fn to_i128(self) -> i128 {
        self as i128
    }
    fn from_i128(x: i128) -> Self {
        match x {
            1 => PaymentRail::Pix,
            2 => PaymentRail::PaymentHyperlink,
            3 => PaymentRail::CardNumber,
            _ => PaymentRail::Unknown,
        }
    }
}

/// `PaymentInstrument::ActionRequired`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ActionRequired {
    Unknown = 0,
    AcceptTos = 1,
}

impl ActionRequired {
    /// `ActionRequired::kMaxValue`.
    pub const MAX_VALUE: ActionRequired = ActionRequired::AcceptTos;
}

impl DenseEnum for ActionRequired {
    const MAX: i128 = ActionRequired::MAX_VALUE as i128;
    fn to_i128(self) -> i128 {
        self as i128
    }
    fn from_i128(x: i128) -> Self {
        match x {
            1 => ActionRequired::AcceptTos,
            _ => ActionRequired::Unknown,
        }
    }
}

/// A payment instrument, such as a bank account or a card. `PaymentInstrument`
/// in C++.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PaymentInstrument {
    instrument_id: i64,
    nickname: String,
    display_icon_url: GURL,
    supported_rails: DenseSet<PaymentRail>,
    is_fido_enrolled: bool,
    action_required: DenseSet<ActionRequired>,
}

impl PaymentInstrument {
    /// The constructor. The C++ defaults of `is_fido_enrolled` (false) and
    /// `action_required` (empty) are passed explicitly.
    pub fn new(
        instrument_id: i64,
        nickname: String,
        display_icon_url: GURL,
        supported_rails: DenseSet<PaymentRail>,
        is_fido_enrolled: bool,
        action_required: DenseSet<ActionRequired>,
    ) -> Self {
        Self {
            instrument_id,
            nickname,
            display_icon_url,
            supported_rails,
            is_fido_enrolled,
            action_required,
        }
    }

    /// `instrument_id()`.
    pub fn instrument_id(&self) -> i64 {
        self.instrument_id
    }

    /// `supported_rails()`.
    pub fn supported_rails(&self) -> DenseSet<PaymentRail> {
        self.supported_rails.clone()
    }

    /// `action_required()`.
    pub fn action_required(&self) -> DenseSet<ActionRequired> {
        self.action_required.clone()
    }

    /// `IsSupported()`.
    pub fn is_supported(&self, payment_rail: PaymentRail) -> bool {
        self.supported_rails.contains(payment_rail)
    }

    /// `nickname()`.
    pub fn nickname(&self) -> &str {
        &self.nickname
    }

    /// `display_icon_url()`.
    pub fn display_icon_url(&self) -> &GURL {
        &self.display_icon_url
    }

    /// `is_fido_enrolled()`.
    pub fn is_fido_enrolled(&self) -> bool {
        self.is_fido_enrolled
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    #[test]
    fn verify_field_values() {
        let payment_instrument = PaymentInstrument::new(
            100,
            "test_nickname".to_string(),
            gurl("http://www.example.com"),
            DenseSet::from_values([PaymentRail::Pix, PaymentRail::Unknown]),
            true,
            DenseSet::from_values([ActionRequired::Unknown, ActionRequired::AcceptTos]),
        );
        assert_eq!(100, payment_instrument.instrument_id());
        assert_eq!("test_nickname", payment_instrument.nickname());
        assert_eq!(
            gurl("http://www.example.com"),
            *payment_instrument.display_icon_url()
        );
        assert!(payment_instrument.is_supported(PaymentRail::Pix));
        assert!(payment_instrument.is_supported(PaymentRail::Unknown));
        assert!(payment_instrument.is_fido_enrolled());
        assert!(payment_instrument
            .action_required()
            .contains(ActionRequired::Unknown));
        assert!(payment_instrument
            .action_required()
            .contains(ActionRequired::AcceptTos));
    }

    #[test]
    fn is_supported_returns_false_for_unsupported_payment_rail() {
        let payment_instrument = PaymentInstrument::new(
            100,
            "test_nickname".to_string(),
            gurl("http://www.example.com"),
            DenseSet::default(),
            false,
            DenseSet::default(),
        );
        assert!(!payment_instrument.is_supported(PaymentRail::Pix));
    }

    #[test]
    fn is_fido_enrolled_returns_false() {
        let payment_instrument = PaymentInstrument::new(
            100,
            "test_nickname".to_string(),
            gurl("http://www.example.com"),
            DenseSet::default(),
            false,
            DenseSet::default(),
        );
        assert!(!payment_instrument.is_fido_enrolled());
    }
}
