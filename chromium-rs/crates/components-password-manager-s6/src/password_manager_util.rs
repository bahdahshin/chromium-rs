// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/common/password_manager_util.{h,cc}`.
//!
//! The C++ matches its regular expressions with the global ICU engine. The Rust
//! functions take the engine as the `engine` parameter, see
//! `components_autofill_s1::autofill_regexes::RegexEngine`.

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
use components_autofill_s1::autofill_regexes::RegexEngine;
use components_autofill_s1::matches_regex_static;
use components_autofill_s8::form_data::FormData;
use components_autofill_s8::form_field_data::FormFieldData;
use components_password_manager_s1::common::password_manager_constants as constants;

/// `kMinAlphabeticCharsForSingleUsername`.
const MIN_ALPHABETIC_CHARS_FOR_SINGLE_USERNAME: usize = 2;

/// `IsLikelyPasswordField`. Whether the name or the id matches the password
/// pattern.
fn is_likely_password_field(engine: &dyn RegexEngine, name: &[u16], id: &[u16]) -> bool {
    matches_regex_static!(engine, name, constants::PASSWORD_RE, None)
        || matches_regex_static!(engine, id, constants::PASSWORD_RE, None)
}

/// `IsMeaningfulNameOrId`. Whether the string has at least
/// `kMinAlphabeticCharsForSingleUsername` alphabetic characters. The string is
/// read as UTF-16, and an unpaired surrogate counts as U+FFFD, as in
/// `base::i18n::UTF16CharIterator`.
fn is_meaningful_name_or_id(s: &[u16]) -> bool {
    let mut meaningful_char_count = 0usize;
    for c in char::decode_utf16(s.iter().copied()) {
        let c = c.unwrap_or(char::REPLACEMENT_CHARACTER);
        if c.is_alphabetic() {
            meaningful_char_count += 1;
            if meaningful_char_count >= MIN_ALPHABETIC_CHARS_FOR_SINGLE_USERNAME {
                return true;
            }
        }
    }
    false
}

/// Whether `haystack` contains `needle` as a substring of bytes.
fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    needle.is_empty() || haystack.windows(needle.len()).any(|w| w == needle)
}

/// `base::ToLowerASCII` on UTF-16 text: only ASCII letters change.
fn to_lower_ascii_u16(s: &[u16]) -> Vec<u16> {
    s.iter()
        .map(|&c| {
            if (u16::from(b'A')..=u16::from(b'Z')).contains(&c) {
                c + 32
            } else {
                c
            }
        })
        .collect()
}

/// Whether the UTF-16 text `haystack` contains the ASCII text `needle`.
fn contains_ascii_u16(haystack: &[u16], needle: &str) -> bool {
    let needle: Vec<u16> = needle.encode_utf16().collect();
    needle.is_empty()
        || haystack
            .windows(needle.len())
            .any(|w| w == needle.as_slice())
}

/// `FormContainsWebauthnAutocomplete`. Whether the last token of a field's
/// autocomplete attribute is `webauthn`, ignoring ASCII case.
pub fn form_contains_webauthn_autocomplete(form: &FormData) -> bool {
    form.fields().iter().any(|field: &FormFieldData| {
        let tokens: Vec<&[u8]> = split_ascii_whitespace(field.autocomplete_attribute());
        tokens.last().is_some_and(|last| {
            last.eq_ignore_ascii_case(constants::AUTOCOMPLETE_WEB_AUTHN.as_bytes())
        })
    })
}

/// `base::SplitStringPiece(s, kWhitespaceASCII, TRIM_WHITESPACE,
/// SPLIT_WANT_NONEMPTY)`. Splits at the ASCII whitespace characters and drops
/// the empty tokens.
fn split_ascii_whitespace(s: &[u8]) -> Vec<&[u8]> {
    s.split(|b| matches!(*b, b' ' | b'\x0c' | b'\n' | b'\r' | b'\t' | b'\x0b'))
        .filter(|token| !token.is_empty())
        .collect()
}

/// `IsRendererRecognizedCredentialForm`. Whether the renderer recognised the
/// form as a credential form: it has a password field, a username autocomplete
/// token, a webauthn token, or a password-like name or id.
pub fn is_renderer_recognized_credential_form(engine: &dyn RegexEngine, form: &FormData) -> bool {
    form.fields().iter().any(|field: &FormFieldData| {
        field.is_password_input_element()
            || contains_bytes(
                field.autocomplete_attribute(),
                constants::AUTOCOMPLETE_USERNAME.as_bytes(),
            )
            || contains_bytes(
                field.autocomplete_attribute(),
                constants::AUTOCOMPLETE_WEB_AUTHN.as_bytes(),
            )
            || is_likely_password_field(engine, field.name_attribute(), field.id_attribute())
    })
}

/// `CanFieldBeConsideredAsSingleUsername`. Whether a field can be considered a
/// single username field, judging by its name, id, label and control type.
pub fn can_field_be_considered_as_single_username(
    name: &[u16],
    id: &[u16],
    label: &[u16],
    r#type: Option<FormControlType>,
) -> bool {
    // Do not consider fields with very short or meaningless names/ids to avoid
    // aggregating multiple unrelated fields on the server. (crbug.com/1209143)
    if !is_meaningful_name_or_id(name) && !is_meaningful_name_or_id(id) {
        return false;
    }
    // Do not consider fields if their HTML attributes indicate they are search
    // fields.
    let search = constants::SEARCH;
    !contains_ascii_u16(&to_lower_ascii_u16(name), search)
        && !contains_ascii_u16(&to_lower_ascii_u16(id), search)
        && !contains_ascii_u16(&to_lower_ascii_u16(label), search)
        // Only autofillable fields have a `type` value.
        && r#type.is_some_and(|t| t != FormControlType::kInputSearch)
}

/// `CanValueBeConsideredAsSingleUsername`. Whether a value can be a username.
/// Values of one symbol are unlikely to be usernames, and values of more than
/// 100 symbols are usually not usernames. The length is in UTF-16 units.
pub fn can_value_be_considered_as_single_username(value: &[u16]) -> bool {
    value.len() > 1 && value.len() <= 100
}

/// `IsLikelyOtp`. Whether the field is likely a one-time password field, by its
/// autocomplete attribute, or by its name or id.
pub fn is_likely_otp(
    engine: &dyn RegexEngine,
    name: &[u16],
    id: &[u16],
    autocomplete: &str,
) -> bool {
    autocomplete.contains(constants::AUTOCOMPLETE_ONE_TIME_PASSWORD)
        || matches_regex_static!(engine, name, constants::ONE_TIME_PWD_RE, None)
        || matches_regex_static!(engine, id, constants::ONE_TIME_PWD_RE, None)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use components_autofill_s1::autofill_regexes::RegexPattern;
    use components_password_manager_s1::common::password_manager_constants as constants;

    use super::*;

    /// An engine that compiles no pattern, as if ICU failed. Every regular
    /// expression then finds no match.
    struct NoRegexEngine;

    impl RegexEngine for NoRegexEngine {
        fn compile(&self, _pattern: &str, _flags: u32) -> Option<Arc<dyn RegexPattern>> {
            None
        }
    }

    fn u16s(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn field(control_type: FormControlType, autocomplete: &str) -> FormFieldData {
        let mut field = FormFieldData::default();
        field.set_form_control_type(control_type);
        field.set_autocomplete_attribute(autocomplete.as_bytes().to_vec());
        field
    }

    fn form_with(fields: Vec<FormFieldData>) -> FormData {
        let mut form = FormData::default();
        form.set_fields(fields);
        form
    }

    #[test]
    fn is_renderer_recognized_credential_form_with_password_field() {
        let form = form_with(vec![field(FormControlType::kInputPassword, "")]);
        assert!(is_renderer_recognized_credential_form(
            &NoRegexEngine,
            &form
        ));
    }

    #[test]
    fn is_renderer_recognized_credential_form_with_username_autocomplete_attribute() {
        let form = form_with(vec![
            field(FormControlType::kInputText, ""),
            field(FormControlType::kInputText, "username"),
        ]);
        assert!(is_renderer_recognized_credential_form(
            &NoRegexEngine,
            &form
        ));
    }

    #[test]
    fn is_renderer_recognized_credential_form_with_family_name_autocomplete_attribute() {
        let form = form_with(vec![
            field(FormControlType::kInputText, ""),
            field(FormControlType::kInputText, "family-name"),
        ]);
        assert!(!is_renderer_recognized_credential_form(
            &NoRegexEngine,
            &form
        ));
    }

    #[test]
    fn form_does_not_contain_webauthn_autocomplete() {
        let form = form_with(vec![
            field(FormControlType::kInputText, "username"),
            field(FormControlType::kInputPassword, "current-password"),
        ]);
        assert!(!form_contains_webauthn_autocomplete(&form));
    }

    #[test]
    fn form_contains_webauthn_autocomplete_literal() {
        let form = form_with(vec![field(FormControlType::kInputText, "webauthn")]);
        assert!(form_contains_webauthn_autocomplete(&form));
    }

    #[test]
    fn form_contains_webauthn_autocomplete_multiple() {
        let form = form_with(vec![field(
            FormControlType::kInputText,
            "username webauthn",
        )]);
        assert!(form_contains_webauthn_autocomplete(&form));
    }

    #[test]
    fn form_contains_webauthn_autocomplete_multiple_upper() {
        let form = form_with(vec![field(
            FormControlType::kInputText,
            "username WebAuthn",
        )]);
        assert!(form_contains_webauthn_autocomplete(&form));
    }

    #[test]
    fn form_contains_webauthn_autocomplete_invalid() {
        let form = form_with(vec![field(
            FormControlType::kInputText,
            "webauthn whatever",
        )]);
        assert!(!form_contains_webauthn_autocomplete(&form));
    }

    #[test]
    fn can_value_be_considered_as_single_username_valid() {
        assert!(can_value_be_considered_as_single_username(&u16s(
            "test_username"
        )));
    }

    #[test]
    fn can_value_be_considered_as_single_username_value_has_otp_size() {
        assert!(!can_value_be_considered_as_single_username(&u16s("t")));
    }

    #[test]
    fn can_value_be_considered_as_single_username_value_empty() {
        assert!(!can_value_be_considered_as_single_username(&u16s("")));
    }

    #[test]
    fn can_value_be_considered_as_single_username_value_too_large() {
        let value = vec![u16::from(b't'); 101];
        assert!(!can_value_be_considered_as_single_username(&value));
    }

    #[test]
    fn can_field_be_considered_as_single_username_valid() {
        assert!(can_field_be_considered_as_single_username(
            &u16s("username"),
            &u16s("username1"),
            &u16s("username"),
            Some(FormControlType::kInputText),
        ));
    }

    #[test]
    fn can_field_be_considered_as_single_username_id_and_name_too_short() {
        assert!(!can_field_be_considered_as_single_username(
            &u16s("u"),
            &u16s("u"),
            &u16s("username"),
            Some(FormControlType::kInputText),
        ));
        // The rule only applies if the 2 attributes are too short.
        assert!(can_field_be_considered_as_single_username(
            &u16s("u"),
            &u16s("username1"),
            &u16s("username"),
            Some(FormControlType::kInputText),
        ));
        assert!(can_field_be_considered_as_single_username(
            &u16s("username"),
            &u16s("u"),
            &u16s("username"),
            Some(FormControlType::kInputText),
        ));
    }

    #[test]
    fn can_field_be_considered_as_single_username_meaningless_id_and_name() {
        let label = u16s("username");
        let text = Some(FormControlType::kInputText);
        assert!(!can_field_be_considered_as_single_username(
            &u16s(":0"),
            &u16s("-0"),
            &label,
            text
        ));
        assert!(!can_field_be_considered_as_single_username(
            &u16s(":0"),
            &u16s(""),
            &label,
            text
        ));
        assert!(!can_field_be_considered_as_single_username(
            &u16s(""),
            &u16s("-1467"),
            &label,
            text
        ));
        // Identifiers with only 1 alphabetic character are rejected.
        assert!(!can_field_be_considered_as_single_username(
            &u16s(":a"),
            &u16s(""),
            &label,
            text
        ));
        assert!(!can_field_be_considered_as_single_username(
            &u16s(""),
            &u16s("______u"),
            &label,
            text
        ));
        // Valid if at least one attribute is meaningful.
        assert!(can_field_be_considered_as_single_username(
            &u16s(":0"),
            &u16s("username1"),
            &label,
            text
        ));
        assert!(can_field_be_considered_as_single_username(
            &u16s("username1"),
            &u16s("-0"),
            &label,
            text
        ));
        // Identifiers with at least 2 alphabetic characters are allowed,
        // including non-ASCII alphabetic characters.
        assert!(can_field_be_considered_as_single_username(
            &u16s("un"),
            &u16s(""),
            &label,
            text
        ));
        assert!(can_field_be_considered_as_single_username(
            &u16s(""),
            &u16s("u_p"),
            &label,
            text
        ));
        assert!(can_field_be_considered_as_single_username(
            &u16s("侍の名前"),
            &u16s(""),
            &label,
            text
        ));
    }

    #[test]
    fn can_field_be_considered_as_single_username_is_search_field() {
        let username = u16s("username");
        let username1 = u16s("username1");
        let search = u16s(constants::SEARCH);
        let text = Some(FormControlType::kInputText);
        assert!(!can_field_be_considered_as_single_username(
            &search, &username1, &username, text
        ));
        assert!(!can_field_be_considered_as_single_username(
            &username, &search, &username, text
        ));
        assert!(!can_field_be_considered_as_single_username(
            &username, &username1, &search, text
        ));
        assert!(!can_field_be_considered_as_single_username(
            &username,
            &username1,
            &username,
            Some(FormControlType::kInputSearch),
        ));
    }

    #[test]
    fn is_likely_otp_true_by_autocomplete() {
        // The name and the id also match the one-time password pattern in the
        // C++ test. That needs an ICU regular expression engine, which this test
        // does not have, see lib.rs.
        assert!(is_likely_otp(
            &NoRegexEngine,
            &u16s("username"),
            &u16s("username1"),
            constants::AUTOCOMPLETE_ONE_TIME_PASSWORD,
        ));
    }

    #[test]
    fn is_likely_otp_false() {
        assert!(!is_likely_otp(
            &NoRegexEngine,
            &u16s("username"),
            &u16s("username1"),
            "username",
        ));
    }

    #[test]
    fn meaningful_name_counts_surrogate_pairs_as_one_character() {
        // U+10400 DESERET CAPITAL LETTER LONG I is alphabetic and takes two
        // UTF-16 units. An unpaired surrogate is not alphabetic.
        assert!(is_meaningful_name_or_id(&u16s("\u{10400}\u{10401}")));
        assert!(!is_meaningful_name_or_id(&[0xD800, u16::from(b'a')]));
    }
}
