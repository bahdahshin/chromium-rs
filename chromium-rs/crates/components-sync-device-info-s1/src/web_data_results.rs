// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/webdata/common/web_data_results.h`: the result types that the
//! web database returns to its callers.
//!
//! The values of [`WDResultType`] are the ones of the Linux and ChromeOS
//! builds. The Windows-only `PASSWORD_IE7_RESULT` is left out, so the values
//! after it are the same as in those builds.

/// `WDResultType`.
/// The variant names are the C++ names.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum WDResultType {
    BOOL_RESULT = 1,
    KEYWORDS_RESULT = 2,
    INT64_RESULT = 3,
    WEB_APP_IMAGES = 4,
    TOKEN_RESULT = 5,
    AUTOFILL_VALUE_RESULT = 6,
    AUTOCOMPLETE_SEARCH_RESULT = 7,
    AUTOCOMPLETE_TABLE_STATS = 8,
    AUTOFILL_CLEANUP_RESULT = 9,
    AUTOFILL_CHANGES = 10,
    AUTOFILL_PROFILES_RESULT = 11,
    AUTOFILL_ENTITY_INSTANCE_RESULT = 12,
    AUTOFILL_LOYALTY_CARD_RESULT = 13,
    AUTOFILL_CLOUDTOKEN_RESULT = 14,
    AUTOFILL_CREDITCARDS_RESULT = 15,
    AUTOFILL_IBANS_RESULT = 16,
    AUTOFILL_CUSTOMERDATA_RESULT = 17,
    AUTOFILL_OFFER_DATA = 18,
    AUTOFILL_VIRTUAL_CARD_USAGE_DATA = 19,
    CREDIT_CARD_BENEFIT_RESULT = 20,
    MASKED_BANK_ACCOUNTS_RESULT = 21,
    PAYMENT_INSTRUMENT_RESULT = 22,
    PAYMENT_INSTRUMENT_CREATION_OPTION_RESULT = 23,
    WRAPPED_BINDING_KEYS_RESULT = 24,
    BROWSER_BOUND_KEY = 25,
    BROWSER_BOUND_KEY_METADATA = 26,
    PAYMENT_WEB_APP_MANIFEST = 27,
    PAYMENT_METHOD_MANIFEST = 28,
    SECURE_PAYMENT_CONFIRMATION = 29,
}

/// `WDTypedResult`: the part of a result that says what it holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WDTypedResult {
    result_type: WDResultType,
}

impl WDTypedResult {
    /// `explicit WDTypedResult(WDResultType type)`.
    pub fn new(result_type: WDResultType) -> Self {
        Self { result_type }
    }

    /// `GetType()`.
    pub fn get_type(&self) -> WDResultType {
        self.result_type
    }
}

/// `WDResult<T>`: a result that holds a value of type `T`. Like the C++ class,
/// it cannot be copied.
#[derive(Debug, PartialEq)]
pub struct WDResult<T> {
    typed: WDTypedResult,
    value: T,
}

impl<T> WDResult<T> {
    /// `WDResult(WDResultType type, const T& v)` and the move overload.
    pub fn new(result_type: WDResultType, value: T) -> Self {
        Self {
            typed: WDTypedResult::new(result_type),
            value,
        }
    }

    /// `GetType()`, inherited from `WDTypedResult`.
    pub fn get_type(&self) -> WDResultType {
        self.typed.get_type()
    }

    /// `GetValue() const`.
    pub fn get_value(&self) -> &T {
        &self.value
    }

    /// `GetValue()` on a non-const result: moves the value out.
    pub fn take_value(self) -> T {
        self.value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_values_skip_the_windows_only_type() {
        assert_eq!(1, WDResultType::BOOL_RESULT as i32);
        assert_eq!(3, WDResultType::INT64_RESULT as i32);
        assert_eq!(4, WDResultType::WEB_APP_IMAGES as i32);
        assert_eq!(29, WDResultType::SECURE_PAYMENT_CONFIRMATION as i32);
    }

    #[test]
    fn result_holds_type_and_value() {
        let result = WDResult::new(WDResultType::INT64_RESULT, 42i64);
        assert_eq!(WDResultType::INT64_RESULT, result.get_type());
        assert_eq!(&42, result.get_value());
        assert_eq!(42, result.take_value());
    }
}
