// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/common/password_manager_constants.h`.
//!
//! The C++ `char16_t` strings are `&str` here. Every one of them is ASCII or
//! valid UTF-16 text, so the UTF-8 form holds the same characters.

use chromium_base::time::TimeDelta;

pub const MINIMUM_PASSWORD_LENGTH: i32 = 9;
pub const SPECIAL_SYMBOLS: &str = "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~";
pub const PASSWORD_REPLACEMENT_CHAR: u16 = 0x2022;

pub const AUTOCOMPLETE_USERNAME: &str = "username";
pub const AUTOCOMPLETE_CURRENT_PASSWORD: &str = "current-password";
pub const AUTOCOMPLETE_NEW_PASSWORD: &str = "new-password";
pub const AUTOCOMPLETE_CREDIT_CARD_PREFIX: &str = "cc-";
pub const AUTOCOMPLETE_ONE_TIME_PASSWORD: &str = "one-time-code";
pub const AUTOCOMPLETE_WEB_AUTHN: &str = "webauthn";

pub const MAX_PASSWORD_NOTE_LENGTH: i32 = 1000;
pub const MAX_PASSWORD_LENGTH_FOR_IMPORT: i32 = 1000;
pub const MAX_USERNAME_LENGTH_FOR_IMPORT: i32 = 1000;
pub const MAX_URL_LENGTH_FOR_IMPORT: i32 = 2048;
pub const MAX_PASSWORDS_PER_CSV_FILE: i32 = 3000;

pub const PASSWORD_MANAGER_AUTH_VALIDITY: TimeDelta = TimeDelta::from_minutes(5);

pub const REMOTE_ACTOR_MANUAL_AUTH_SAVE_TO_GPM_DEFAULT_VALUE: i32 = 3;

pub const SOCIAL_SECURITY_RE: &str = "ssn|social.?security.?(num(ber)?|#)*";

pub const ONE_TIME_PWD_RE: &str = concat!(
    // "One time" is good signal that it is an OTP field.
    "one.?time|",
    // The main tokens are good signals, but they are short, require word
    // boundaries around them.
    "(?:\\b|_)(?:otp|otc|totp|sms|2fa|mfa)(?:\\b|_)|",
    // Alternatively, require companion tokens before or after the main tokens.
    "(?:otp|otc|totp|sms|2fa|mfa).?(?:code|token|input|val|pin|login|verif|",
    "pass|pwd|psw|auth|field)|",
    "(?:verif(?:y|ication)?|email|phone|text|login|input|txt|user).?(?:otp|",
    "otc|totp|sms|2fa|mfa)|",
    // Sometimes the main tokens are combined with each other.
    "sms.?otp|mfa.?otp|",
    // "code" is not so strong signal as the main tokens, but in combination
    // with "verification" and its variations it is.
    "verif(?:y|ication)?.?code|(?:\\b|_)vcode|",
    // 'Second factor' and its variations are good signals.
    "(?:second|two|2).?factor|",
    // A couple of custom strings that are usually OTP fields.
    "wfls-token|email_code",
);

pub const HIDDEN_VALUE_RE: &str = "^(\\W)\\1+$";
pub const EMAIL_VALUE_RE: &str =
    "^[a-zA-Z0-9.!#$%&’*+/=?^_`{|}~-]+@[a-zA-Z0-9-]+(?:\\.[a-zA-Z0-9-]+)*$";
pub const PHONE_VALUE_RE: &str = "^[0-9()+-]{7,25}$";
pub const USERNAME_LIKE_VALUE_RE: &str = "[A-Za-z0-9_\\-.]{7,30}";
pub const SEARCH: &str = "search";

pub const PASSWORD_RE: &str = concat!(
    // Synonyms and abbreviations of password.
    "pass(?:word|code)|pas(?:word|code)|pswrd|psw|pswd|pwd|parole|watchword|",
    // Translations.
    "pasahitza|parol|lozinka|sifr|contrasenya|heslo|adgangskode|losen|",
    "wachtwoord|paswoord|salasana|passe|contrasinal|passwort|jelszo|",
    "sandi|signum|slaptazodis|kata|passord|haslo|senha|geslo|contrasena|",
    "khau",
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants() {
        assert_eq!(MINIMUM_PASSWORD_LENGTH, 9);
        assert_eq!(PASSWORD_MANAGER_AUTH_VALIDITY, TimeDelta::from_minutes(5));
        assert_eq!(SEARCH, "search");
    }
}
