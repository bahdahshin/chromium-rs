// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/autofill_regex_constants.h`.
//!
//! The C++ patterns are `char16_t` arrays. They are valid Unicode text, so they
//! are `&str` here. The functions in [`crate::autofill_regexes`] take a pattern
//! as `&str`, and the engine supplied by the caller compiles it.

/// `kCardCvcRe`.
pub const CARD_CVC_RE: &str = "verification|card.?identification|security.?code|card.?code|security.?value|security.?number|card.?pin|c-v-v|c\u{f3}digo de seguran\u{e7}a|c\u{f3}digo de seguridad|karten.?pr\u{fc}fn|(?:cvn|cvv|cvc|csc|cvd|ccv)|\\bcid\\b|cccid";

/// `kAugmentedPhoneCountryCodeExtractionRe`.
pub const AUGMENTED_PHONE_COUNTRY_CODE_EXTRACTION_RE: &str =
    "^[^0-9+]*(?:\\+|00)\\s*([1-9]\\d{0,3})\\D*$";

/// `kAugmentedPhoneCountryCodeParsingRe`.
pub const AUGMENTED_PHONE_COUNTRY_CODE_PARSING_RE: &str = "^[^\\p{N}+]*(?:\\+|00)\\s*(?:[2-9]\\d{0,2}|1\\s?[^\\p{L}\\p{N}\\s]?\\s?(?:\\d{3})?)[^\\p{N}]*$";

/// `kUPIVirtualPaymentAddressRe`.
pub const UPI_VIRTUAL_PAYMENT_ADDRESS_RE: &str = "^[\\w.+-_]+@(\\w+\\.ifsc\\.npci|aadhaar\\.npci|mobile\\.npci|rupay\\.npci|airtel|airtelpaymentsbank|albk|allahabadbank|allbank|andb|apb|apl|axis|axisbank|axisgo|bandhan|barodampay|birla|boi|cbin|cboi|centralbank|cmsidfc|cnrb|csbcash|csbpay|cub|dbs|dcb|dcbbank|denabank|dlb|eazypay|equitas|ezeepay|fbl|federal|finobank|hdfcbank|hsbc|icici|idbi|idbibank|idfc|idfcbank|idfcnetc|ikwik|imobile|indbank|indianbank|indianbk|indus|iob|jkb|jsb|jsbp|karb|karurvysyabank|kaypay|kbl|kbl052|kmb|kmbl|kotak|kvb|kvbank|lime|lvb|lvbank|mahb|obc|okaxis|okbizaxis|okhdfcbank|okicici|oksbi|paytm|payzapp|pingpay|pnb|pockets|psb|purz|rajgovhdfcbank|rbl|sbi|sc|scb|scbl|scmobile|sib|srcb|synd|syndbank|syndicate|tjsb|tjsp|ubi|uboi|uco|unionbank|unionbankofindia|united|upi|utbi|vijayabank|vijb|vjb|ybl|yesbank|yesbankltd)$";

/// `kCreditCardCVCPattern`.
pub const CREDIT_CARD_CVC_PATTERN: &str = "^\\d{3,4}$";

/// `kCreditCard4DigitExpYearPattern`.
pub const CREDIT_CARD4_DIGIT_EXP_YEAR_PATTERN: &str = "^[2][0][1-9][0-9]$";

/// `kUrlSearchActionRe`.
pub const URL_SEARCH_ACTION_RE: &str = "/search(/|((\\w*\\.\\w+)?$))";
