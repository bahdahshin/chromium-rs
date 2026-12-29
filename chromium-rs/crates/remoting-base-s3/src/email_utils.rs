// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/email_utils.h` and `.cc`, for `ElideEmail`.
//!
//! The text is UTF-16, as in the C++ code, so the lengths are counted in
//! UTF-16 code units. A surrogate pair is never split. `FormatEmailForDisplay`
//! is not ported; see the crate documentation.

/// Default maximum length of an elided email, in UTF-16 code units.
pub const DEFAULT_MAX_EMAIL_LENGTH: usize = 36;

/// The ellipsis character, U+2026.
const ELLIPSIS: u16 = 0x2026;

fn is_lead_surrogate(unit: u16) -> bool {
    (0xD800..=0xDBFF).contains(&unit)
}

fn is_trail_surrogate(unit: u16) -> bool {
    (0xDC00..=0xDFFF).contains(&unit)
}

/// Returns the index of the character boundary at or before `pos`. This is
/// `base::i18n::UTF16CharIterator::LowerBound`: a position on the trail
/// surrogate of a pair moves back to the start of the pair.
fn lower_bound(text: &[u16], pos: usize) -> usize {
    if pos > 0
        && text.get(pos).is_some_and(|&unit| is_trail_surrogate(unit))
        && text
            .get(pos - 1)
            .is_some_and(|&unit| is_lead_surrogate(unit))
    {
        pos - 1
    } else {
        pos
    }
}

/// Returns the index of the character boundary at or after `pos`. This is
/// `base::i18n::UTF16CharIterator::UpperBound`: a position on the trail
/// surrogate of a pair moves forward past the pair.
fn upper_bound(text: &[u16], pos: usize) -> usize {
    if pos > 0
        && text.get(pos).is_some_and(|&unit| is_trail_surrogate(unit))
        && text
            .get(pos - 1)
            .is_some_and(|&unit| is_lead_surrogate(unit))
    {
        pos + 1
    } else {
        pos
    }
}

/// Returns the longest prefix of `text` of at most `max_len` code units that
/// ends on a character boundary.
fn safe_prefix(text: &[u16], max_len: usize) -> &[u16] {
    if text.len() <= max_len {
        return text;
    }
    let pos = lower_bound(text, max_len);
    text.get(..pos).unwrap_or_default()
}

/// Returns the longest suffix of `text` of at most `max_len` code units that
/// starts on a character boundary.
fn safe_suffix(text: &[u16], max_len: usize) -> &[u16] {
    if max_len == 0 {
        return &[];
    }
    if text.len() <= max_len {
        return text;
    }
    let start_pos = text.len() - max_len;
    // If `start_pos` is on a trail surrogate, `upper_bound` moves past it to
    // the next character boundary.
    let pos = upper_bound(text, start_pos);
    text.get(pos..).unwrap_or_default()
}

/// Concatenates the pieces into one string.
fn concat(pieces: &[&[u16]]) -> Vec<u16> {
    pieces
        .iter()
        .flat_map(|piece| piece.iter().copied())
        .collect()
}

/// Shortens `text` to `budget` code units by removing its end and adding an
/// ellipsis.
fn tail_elide(text: &[u16], budget: usize) -> Vec<u16> {
    if text.len() <= budget {
        return text.to_vec();
    }
    if budget <= 1 {
        return if budget == 0 {
            Vec::new()
        } else {
            vec![ELLIPSIS]
        };
    }
    let prefix = safe_prefix(text, budget - 1);
    concat(&[prefix, &[ELLIPSIS]])
}

/// Shortens `text` to `budget` code units by removing its middle and adding
/// an ellipsis. The prefix gets `prefix_weight_numerator /
/// prefix_weight_denominator` of the space that is left, and the suffix the
/// rest.
fn middle_elide(
    text: &[u16],
    budget: usize,
    prefix_weight_numerator: usize,
    prefix_weight_denominator: usize,
) -> Vec<u16> {
    if text.len() <= budget {
        return text.to_vec();
    }
    if budget <= 1 {
        return if budget == 0 {
            Vec::new()
        } else {
            vec![ELLIPSIS]
        };
    }
    let chars_available = budget - 1;
    let prefix_len = std::cmp::max(
        1,
        (chars_available * prefix_weight_numerator) / prefix_weight_denominator,
    );
    let suffix_len = chars_available.saturating_sub(prefix_len);

    let prefix = safe_prefix(text, prefix_len);
    let suffix = safe_suffix(text, suffix_len);

    concat(&[prefix, &[ELLIPSIS], suffix])
}

/// Shortens an email address to at most `max_length` code units for display.
///
/// The user name keeps its start, and the domain keeps its end, so that the
/// registrable domain is always visible. An address that is not a valid email
/// is elided in the middle.
pub fn elide_email(email: &[u16], max_length: usize) -> Vec<u16> {
    if email.len() <= max_length {
        return email.to_vec();
    }

    if max_length <= 1 {
        return if max_length == 0 {
            Vec::new()
        } else {
            vec![ELLIPSIS]
        };
    }

    let at_pos = email.iter().rposition(|&unit| unit == u16::from(b'@'));
    // If this is not a valid email (no '@', or '@' at either end), or
    // `max_length` is too small to split into <user>@<domain>, elide the whole
    // string in the middle.
    let at_pos = match at_pos {
        Some(pos) if pos != 0 && pos + 1 != email.len() && max_length > 2 => pos,
        _ => return middle_elide(email, max_length, 1, 2),
    };

    let username = email.get(..at_pos).unwrap_or_default();
    let domain = email.get(at_pos + 1..).unwrap_or_default();

    // One code unit is reserved for '@'.
    let available = max_length - 1;

    // Balanced target: give each half roughly equal base budget.
    let target_username = available / 2;
    let target_domain = available - target_username;

    let (username_budget, domain_budget) = if username.len() <= target_username {
        // The user name is short: give all the remaining budget to the domain.
        let username_budget = username.len();
        (username_budget, available - username_budget)
    } else if domain.len() <= target_domain {
        // The domain is short: give all the remaining budget to the user name.
        let domain_budget = domain.len();
        (available - domain_budget, domain_budget)
    } else {
        // Both are long.
        (target_username, target_domain)
    };

    let elided_username = tail_elide(username, username_budget);
    // For the domain, give 1/3 to the prefix and 2/3 to the suffix, so that the
    // authentic registrable domain and TLD are favored.
    let elided_domain = middle_elide(domain, domain_budget, 1, 3);

    concat(&[&elided_username, &[u16::from(b'@')], &elided_domain])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u16s(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn utf8(units: &[u16]) -> String {
        String::from_utf16(units).expect("valid UTF-16")
    }

    const K_SMALL_MAX_LENGTH_EMAIL: &str = "user@example.com";
    const K_SMALL_MAX_LENGTH_NON_EMAIL: &str = "remote_collaborator";

    #[test]
    fn short_email_not_truncated() {
        assert_eq!(
            elide_email(&u16s("collaborator@example.com"), DEFAULT_MAX_EMAIL_LENGTH),
            u16s("collaborator@example.com")
        );
    }

    #[test]
    fn exact_length_not_truncated() {
        let email = u16s("123456789012345678@example12345.com");
        assert_eq!(email.len(), 35);
        assert_eq!(elide_email(&email, 35), email);
    }

    #[test]
    fn long_username_short_domain_preserves_username_prefix_and_domain() {
        // Username is 35 chars, domain is 11 chars. Total: 47 > 36.
        let elided = utf8(&elide_email(
            &u16s("remote.assistance.collaborator.user@example.com"),
            DEFAULT_MAX_EMAIL_LENGTH,
        ));
        assert!(elided.encode_utf16().count() <= DEFAULT_MAX_EMAIL_LENGTH);
        // Domain is untouched.
        assert!(elided.ends_with("@example.com"));
        // Username prefix is preserved with tail ellipsis.
        assert!(elided.starts_with("remote.assistance"));
        assert!(elided.contains("…@example.com"));
    }

    #[test]
    fn long_domain_short_username_preserves_domain_suffix() {
        // Username is 7 chars, domain is 57 chars.
        let elided = utf8(&elide_email(
            &u16s("support@corporate.verification.security.example.com.untrusted.tld"),
            DEFAULT_MAX_EMAIL_LENGTH,
        ));
        assert!(elided.encode_utf16().count() <= DEFAULT_MAX_EMAIL_LENGTH);
        // Username is untouched.
        assert!(elided.starts_with("support@"));
        // Authentic domain suffix is preserved, defeating spoofing.
        assert!(elided.ends_with("untrusted.tld"));
        assert!(elided.contains('…'));
    }

    #[test]
    fn both_long_preserves_both_parts() {
        let elided = utf8(&elide_email(
            &u16s("remote.assistance.collaborator.session@verification.support.fake.tld"),
            DEFAULT_MAX_EMAIL_LENGTH,
        ));
        assert!(elided.encode_utf16().count() <= DEFAULT_MAX_EMAIL_LENGTH);
        // Preserves username head.
        assert!(elided.starts_with("remote.assist"));
        // Preserves authentic domain tail.
        assert!(elided.ends_with("fake.tld"));
        assert!(elided.contains('@'));
    }

    #[test]
    fn domain_spoof_attack_preserves_true_suffix() {
        let elided = utf8(&elide_email(
            &u16s("operator@example.com.fake-service.subdomain.attacker.untrusted.tld"),
            DEFAULT_MAX_EMAIL_LENGTH,
        ));
        assert!(elided.encode_utf16().count() <= DEFAULT_MAX_EMAIL_LENGTH);
        assert!(elided.starts_with("operator@"));
        assert!(elided.ends_with("untrusted.tld"));
    }

    #[test]
    fn non_email_identity_middle_elided() {
        let elided = utf8(&elide_email(
            &u16s("remote_assistance_desktop_collaborator_session_id"),
            DEFAULT_MAX_EMAIL_LENGTH,
        ));
        assert!(elided.encode_utf16().count() <= DEFAULT_MAX_EMAIL_LENGTH);
        // Both head and tail are preserved.
        assert!(elided.starts_with("remote_assistance"));
        assert!(elided.ends_with("session_id"));
        assert!(elided.contains('…'));
    }

    #[test]
    fn unicode_and_surrogate_pairs_do_not_split() {
        // Includes emojis (surrogate pairs) and CJK.
        let elided = elide_email(
            &u16s("user_🚀_test_🌟_extra_long_name@subdomain_测试_🚀_example.com"),
            DEFAULT_MAX_EMAIL_LENGTH,
        );
        assert!(elided.len() <= DEFAULT_MAX_EMAIL_LENGTH);
        assert!(utf8(&elided).ends_with("example.com"));
        // The string is valid UTF-16 with no lone surrogates.
        let mut i = 0;
        while i < elided.len() {
            let unit = elided.get(i).copied().unwrap_or(0);
            if is_lead_surrogate(unit) {
                // A lead surrogate must be followed by a trail surrogate.
                let next = elided.get(i + 1).copied().unwrap_or(0);
                assert!(is_trail_surrogate(next));
                i += 2;
            } else {
                // Must not be an isolated trail surrogate.
                assert!(!is_trail_surrogate(unit));
                i += 1;
            }
        }
    }

    #[test]
    fn small_max_length() {
        let email = u16s(K_SMALL_MAX_LENGTH_EMAIL);
        assert!(elide_email(&email, 0).is_empty());
        assert_eq!(elide_email(&email, 1), vec![ELLIPSIS]);
        assert!(elide_email(&email, 2).len() <= 2);
        assert!(elide_email(&email, 3).len() <= 3);
        assert!(elide_email(&email, 5).len() <= 5);

        let non_email = u16s(K_SMALL_MAX_LENGTH_NON_EMAIL);
        assert!(elide_email(&non_email, 0).is_empty());
        assert_eq!(elide_email(&non_email, 1), vec![ELLIPSIS]);
        assert!(elide_email(&non_email, 2).len() <= 2);
    }

    #[test]
    fn surrogate_boundaries_move_inward_and_outward() {
        // "a" + U+1F680 (two code units) + "b".
        let text = u16s("a🚀b");
        assert_eq!(lower_bound(&text, 2), 1);
        assert_eq!(upper_bound(&text, 2), 3);
        assert_eq!(lower_bound(&text, 1), 1);
        assert_eq!(upper_bound(&text, 1), 1);
        assert_eq!(safe_prefix(&text, 2), &text[..1]);
        assert_eq!(safe_suffix(&text, 2), &text[3..]);
    }
}
