// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/payments/core/payments_validators.{h,cc}`.
//!
//! The C++ uses RE2 for the three formats. Each pattern is a plain
//! character check here, which matches the whole string as RE2::FullMatch
//! does.

use chromium_mojom::components::payments::mojom::payment_request_data::{
    AddressErrors, PayerErrors, PaymentValidationErrors,
};

/// The longest string accepted in an error message, in bytes.
const MAXIMUM_STRING_LENGTH: usize = 2048;

/// `RE2::FullMatch(code, "[A-Z]{3}")` and `"[A-Z]{2}"` with the given count.
fn is_upper_letters(text: &str, count: usize) -> bool {
    text.len() == count && text.bytes().all(|b| b.is_ascii_uppercase())
}

/// `RE2::FullMatch(amount, "-?[0-9]+(\\.[0-9]+)?")`.
fn is_valid_amount(amount: &str) -> bool {
    let unsigned = amount.strip_prefix('-').unwrap_or(amount);
    let (integer, fraction) = match unsigned.split_once('.') {
        Some((integer, fraction)) => (integer, Some(fraction)),
        None => (unsigned, None),
    };
    let all_digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    all_digits(integer) && fraction.is_none_or(all_digits)
}

/// `payments::PaymentsValidators`. The C++ class has only static functions,
/// so they are free functions here.
///
/// The `optional_error_message` argument is the C++ `std::string*`: when it is
/// `Some`, the error text is written to it on failure and left alone on success.
/// A null C++ pointer is `None` in the nested validators below.
pub fn is_valid_currency_code_format(
    code: &str,
    optional_error_message: Option<&mut String>,
) -> bool {
    if is_upper_letters(code, 3) {
        return true;
    }
    if let Some(message) = optional_error_message {
        *message = format!(
            "'{code}' is not a valid ISO 4217 currency code, should be well-formed 3-letter alphabetic code."
        );
    }
    false
}

/// `PaymentsValidators::IsValidAmountFormat`: an optional minus sign, digits,
/// and an optional fraction of digits.
pub fn is_valid_amount_format(amount: &str, optional_error_message: Option<&mut String>) -> bool {
    if is_valid_amount(amount) {
        return true;
    }
    if let Some(message) = optional_error_message {
        *message = format!("'{amount}' is not a valid amount format");
    }
    false
}

/// `PaymentsValidators::IsValidCountryCodeFormat`: two upper case letters.
pub fn is_valid_country_code_format(
    code: &str,
    optional_error_message: Option<&mut String>,
) -> bool {
    if is_upper_letters(code, 2) {
        return true;
    }
    if let Some(message) = optional_error_message {
        *message = format!(
            "'{code}' is not a valid CLDR country code, should be 2 upper case letters [A-Z]"
        );
    }
    false
}

/// `PaymentsValidators::IsValidErrorMsgFormat`: at most 2048 bytes.
pub fn is_valid_error_msg_format(error: &str, optional_error_message: Option<&mut String>) -> bool {
    if error.len() <= MAXIMUM_STRING_LENGTH {
        return true;
    }
    if let Some(message) = optional_error_message {
        *message = "Error message should be at most 2048 characters long".to_string();
    }
    false
}

/// `PaymentsValidators::IsValidAddressErrorsFormat`. `None` is a null
/// `AddressErrorsPtr`, which is invalid.
pub fn is_valid_address_errors_format(
    errors: Option<&AddressErrors>,
    mut optional_error_message: Option<&mut String>,
) -> bool {
    let Some(errors) = errors else {
        return false;
    };
    [
        &errors.address_line,
        &errors.city,
        &errors.country,
        &errors.dependent_locality,
        &errors.organization,
        &errors.phone,
        &errors.postal_code,
        &errors.recipient,
        &errors.region,
        &errors.sorting_code,
    ]
    .into_iter()
    .all(|field| is_valid_error_msg_format(field, optional_error_message.as_deref_mut()))
}

/// `PaymentsValidators::IsValidPayerErrorsFormat`. `None` is a null
/// `PayerErrorsPtr`, which is invalid.
pub fn is_valid_payer_errors_format(
    errors: Option<&PayerErrors>,
    mut optional_error_message: Option<&mut String>,
) -> bool {
    let Some(errors) = errors else {
        return false;
    };
    [&errors.email, &errors.name, &errors.phone]
        .into_iter()
        .all(|field| is_valid_error_msg_format(field, optional_error_message.as_deref_mut()))
}

/// `PaymentsValidators::IsValidPaymentValidationErrorsFormat`. `None` is a
/// null `PaymentValidationErrorsPtr`, which is invalid.
pub fn is_valid_payment_validation_errors_format(
    errors: Option<&PaymentValidationErrors>,
    mut optional_error_message: Option<&mut String>,
) -> bool {
    let Some(errors) = errors else {
        return false;
    };
    is_valid_error_msg_format(&errors.error, optional_error_message.as_deref_mut())
        && is_valid_address_errors_format(
            Some(&errors.shipping_address),
            optional_error_message.as_deref_mut(),
        )
        && is_valid_payer_errors_format(Some(&errors.payer), optional_error_message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn long_string_2049() -> String {
        "a".repeat(2049)
    }

    /// Runs a validator with a message and without one, as the C++ tests do,
    /// and checks that both agree on the result.
    fn check(validate: impl Fn(&str, Option<&mut String>) -> bool, input: &str, expected: bool) {
        let mut error_message = String::new();
        assert_eq!(
            expected,
            validate(input, Some(&mut error_message)),
            "{input}"
        );
        assert_eq!(
            expected,
            error_message.is_empty(),
            "{input}: {error_message}"
        );
        assert_eq!(expected, validate(input, None), "{input}");
    }

    #[test]
    fn currency_codes() {
        let long = long_string_2049();
        let cases: [(&str, bool); 8] = [
            ("USD", true),
            ("US1", false),
            ("US", false),
            ("USDO", false),
            ("usd", false),
            ("ANYSTRING", false),
            ("", false),
            (&long, false),
        ];
        for (code, expected) in cases {
            check(is_valid_currency_code_format, code, expected);
        }
    }

    #[test]
    fn amounts() {
        let cases: [(&str, bool); 25] = [
            ("0", true),
            ("-0", true),
            ("1", true),
            ("10", true),
            ("-3", true),
            ("10.99", true),
            ("-3.00", true),
            ("01234567890123456789.0123456789", true),
            ("01234567890123456789012345678.9", true),
            ("012345678901234567890123456789", true),
            ("-01234567890123456789.0123456789", true),
            ("-01234567890123456789012345678.9", true),
            ("-012345678901234567890123456789", true),
            ("", false),
            ("-", false),
            ("notdigits", false),
            ("ALSONOTDIGITS", false),
            ("10.", false),
            (".99", false),
            ("-10.", false),
            ("-.99", false),
            ("10-", false),
            ("1-0", false),
            ("1.0.0", false),
            ("1/3", false),
        ];
        for (amount, expected) in cases {
            check(is_valid_amount_format, amount, expected);
        }
    }

    #[test]
    fn country_codes() {
        let cases: [(&str, bool); 6] = [
            ("US", true),
            ("U1", false),
            ("U", false),
            ("us", false),
            ("USA", false),
            ("", false),
        ];
        for (code, expected) in cases {
            check(is_valid_country_code_format, code, expected);
        }
    }

    /// One field of a `PaymentValidationErrors` set to `value`, and the
    /// expected result. Field names are those of the C++ test cases.
    fn validation_errors(field: &str, value: &str) -> PaymentValidationErrors {
        let mut errors = PaymentValidationErrors {
            error: String::new(),
            payer: PayerErrors::default(),
            shipping_address: AddressErrors::default(),
        };
        let value = value.to_string();
        match field {
            "error" => errors.error = value,
            "payer_email" => errors.payer.email = value,
            "payer_name" => errors.payer.name = value,
            "payer_phone" => errors.payer.phone = value,
            "shipping_address_address_line" => errors.shipping_address.address_line = value,
            "shipping_address_city" => errors.shipping_address.city = value,
            "shipping_address_country" => errors.shipping_address.country = value,
            "shipping_address_dependent_locality" => {
                errors.shipping_address.dependent_locality = value
            }
            "shipping_address_organization" => errors.shipping_address.organization = value,
            "shipping_address_phone" => errors.shipping_address.phone = value,
            "shipping_address_postal_code" => errors.shipping_address.postal_code = value,
            "shipping_address_recipient" => errors.shipping_address.recipient = value,
            "shipping_address_region" => errors.shipping_address.region = value,
            "shipping_address_sorting_code" => errors.shipping_address.sorting_code = value,
            other => panic!("unknown field {other}"),
        }
        errors
    }

    const FIELDS: [&str; 14] = [
        "error",
        "payer_email",
        "payer_name",
        "payer_phone",
        "shipping_address_address_line",
        "shipping_address_city",
        "shipping_address_country",
        "shipping_address_dependent_locality",
        "shipping_address_organization",
        "shipping_address_phone",
        "shipping_address_postal_code",
        "shipping_address_recipient",
        "shipping_address_region",
        "shipping_address_sorting_code",
    ];

    #[test]
    fn payment_validation_errors_format() {
        let long = long_string_2049();
        for field in FIELDS {
            let valid = validation_errors(field, "test");
            let mut error_message = String::new();
            assert!(
                is_valid_payment_validation_errors_format(Some(&valid), Some(&mut error_message)),
                "{field}: {error_message}"
            );

            let too_long = validation_errors(field, &long);
            let mut error_message = String::new();
            assert!(
                !is_valid_payment_validation_errors_format(
                    Some(&too_long),
                    Some(&mut error_message)
                ),
                "{field}"
            );
            assert_eq!(
                "Error message should be at most 2048 characters long",
                error_message
            );
            assert!(!is_valid_payment_validation_errors_format(
                Some(&too_long),
                None
            ));
        }
    }

    #[test]
    fn null_pointers_are_invalid() {
        assert!(!is_valid_payment_validation_errors_format(None, None));
        assert!(!is_valid_address_errors_format(None, None));
        assert!(!is_valid_payer_errors_format(None, None));
    }

    #[test]
    fn message_is_kept_at_the_limit() {
        assert!(is_valid_error_msg_format(&"a".repeat(2048), None));
        assert!(!is_valid_error_msg_format(&"a".repeat(2049), None));
    }
}
