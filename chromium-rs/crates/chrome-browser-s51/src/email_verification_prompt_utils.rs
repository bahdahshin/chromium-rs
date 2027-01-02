// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/autofill/email_verifier/email_verification_prompt_utils.h`
//! and `.cc`.
//!
//! The string lookups of `l10n_util` are a trait, [`EmailVerifierStrings`],
//! because the resource bundle is not in this crate. The message ids are an
//! enum. Their numbers are given out at build time, so they are not written
//! here.

use ui_gfx_s1::range::Range;

/// The messages of `components_strings.grd` that this file uses. These are the
/// `IDS_AUTOFILL_EMAIL_VERIFIER_*` resource ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageId {
    /// `IDS_AUTOFILL_EMAIL_VERIFIER_PROMPT_BODY`: three placeholders, the
    /// issuer, the email and the settings link.
    AutofillEmailVerifierPromptBody,
    /// `IDS_AUTOFILL_EMAIL_VERIFIER_PROMPT_SETTINGS_LINK`.
    AutofillEmailVerifierPromptSettingsLink,
}

/// The `l10n_util` functions that the email verifier uses. Strings are UTF-16,
/// as `std::u16string` is in C++.
pub trait EmailVerifierStrings {
    /// `l10n_util::GetStringUTF16(id)`.
    fn get_string_utf16(&self, id: MessageId) -> Vec<u16>;

    /// `l10n_util::GetStringFUTF16(id, substitutions, &offsets)`: returns the
    /// formatted text and the offset in it of each substitution, in order.
    fn get_string_f_utf16(&self, id: MessageId, substitutions: &[&[u16]])
        -> (Vec<u16>, Vec<usize>);
}

/// `autofill::EmailVerificationPromptBody`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmailVerificationPromptBody {
    pub text: Vec<u16>,
    pub link_range: Range,
}

/// `autofill::FormatEmailVerificationPromptBody`.
pub fn format_email_verification_prompt_body(
    strings: &impl EmailVerifierStrings,
    issuer: &[u16],
    email: &[u16],
) -> EmailVerificationPromptBody {
    let link_text = strings.get_string_utf16(MessageId::AutofillEmailVerifierPromptSettingsLink);
    let (text, offsets) = strings.get_string_f_utf16(
        MessageId::AutofillEmailVerifierPromptBody,
        &[issuer, email, &link_text],
    );
    // CHECK_EQ(offsets.size(), 3u)
    assert_eq!(offsets.len(), 3, "the prompt body has three substitutions");
    let link_start = offsets.get(2).copied().unwrap_or_default();
    let link_end = link_start + link_text.len();
    EmailVerificationPromptBody {
        text,
        // gfx::Range(start, end). The offsets are within the text, which is
        // far below the limit of a Range.
        link_range: Range::try_new(link_start, link_end).unwrap_or_else(Range::invalid_range),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    /// A fake resource bundle with the English texts of the tests. The body
    /// template is `Verify $1 for $2. Manage in $3.`.
    struct FakeStrings;

    impl EmailVerifierStrings for FakeStrings {
        fn get_string_utf16(&self, id: MessageId) -> Vec<u16> {
            match id {
                MessageId::AutofillEmailVerifierPromptSettingsLink => utf16("Settings"),
                MessageId::AutofillEmailVerifierPromptBody => {
                    utf16("Verify $1 for $2. Manage in $3.")
                }
            }
        }

        fn get_string_f_utf16(
            &self,
            id: MessageId,
            substitutions: &[&[u16]],
        ) -> (Vec<u16>, Vec<usize>) {
            assert_eq!(id, MessageId::AutofillEmailVerifierPromptBody);
            let template = utf16("Verify $1 for $2. Manage in $3.");
            let mut text = Vec::new();
            let mut offsets = Vec::new();
            let mut chars = template.iter().copied().peekable();
            while let Some(c) = chars.next() {
                let placeholder = (c == u16::from(b'$'))
                    .then(|| chars.peek().copied())
                    .flatten()
                    .and_then(|d| char::from_u32(u32::from(d))?.to_digit(10))
                    .filter(|n| (1..=3).contains(n));
                match placeholder {
                    Some(n) => {
                        chars.next();
                        offsets.push(text.len());
                        let value = substitutions.get(n as usize - 1).copied().unwrap_or(&[]);
                        text.extend_from_slice(value);
                    }
                    None => text.push(c),
                }
            }
            (text, offsets)
        }
    }

    #[test]
    fn formats_body_and_settings_link_range() {
        let body = format_email_verification_prompt_body(
            &FakeStrings,
            &utf16("issuer.com"),
            &utf16("user@example.com"),
        );
        assert_eq!(
            body.text,
            utf16("Verify issuer.com for user@example.com. Manage in Settings.")
        );
        // "Verify issuer.com for user@example.com. Manage in " is 50 code units.
        assert!(!body.link_range.is_empty());
        assert_eq!(body.link_range.start(), 50);
        assert_eq!(body.link_range.end(), 58);
        assert!(body.link_range.end() <= body.text.len());
        assert_eq!(
            body.text
                .get(body.link_range.start()..body.link_range.end()),
            Some(utf16("Settings").as_slice())
        );
    }
}
