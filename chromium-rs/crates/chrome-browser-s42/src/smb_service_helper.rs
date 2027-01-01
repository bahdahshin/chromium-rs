// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of chrome/browser/ash/smb_client/smb_service_helper.{h,cc}.
//!
//! The C++ writes its outputs only when parsing succeeds. Here each parser
//! returns `None` on failure, so no output is set in that case.

use chromium_base::strings::trim_ascii_whitespace;

/// `base::SplitString` with `TRIM_WHITESPACE` and `SPLIT_WANT_ALL`: splits at
/// every `separator`, trims each part, and keeps the empty parts.
fn split_trimmed(text: &str, separator: char) -> Vec<&str> {
    text.split(separator).map(trim_ascii_whitespace).collect()
}

/// Parses `user@realm` and returns `(user_name, workgroup)`. The workgroup is
/// the realm in upper-case ASCII.
pub fn parse_user_principal_name(user_principal_name: &str) -> Option<(String, String)> {
    match split_trimmed(user_principal_name, '@').as_slice() {
        [user, realm] if !user.is_empty() && !realm.is_empty() => {
            Some(((*user).to_owned(), realm.to_ascii_uppercase()))
        }
        _ => None,
    }
}

/// Parses `DOMAIN\user` and returns `(user_name, workgroup)`. The workgroup is
/// the domain in upper-case ASCII.
pub fn parse_down_level_logon_name(logon_name: &str) -> Option<(String, String)> {
    match split_trimmed(logon_name, '\\').as_slice() {
        [domain, user] if !domain.is_empty() && !user.is_empty() => {
            Some(((*user).to_owned(), domain.to_ascii_uppercase()))
        }
        _ => None,
    }
}

/// Parses a user name in any of the formats above. A name in neither format is
/// taken as a plain user name, and then there is no workgroup.
pub fn parse_user_name(name: &str) -> Option<(String, Option<String>)> {
    if name.contains('@') {
        parse_user_principal_name(name).map(|(user, workgroup)| (user, Some(workgroup)))
    } else if name.contains('\\') {
        parse_down_level_logon_name(name).map(|(user, workgroup)| (user, Some(workgroup)))
    } else {
        Some((name.to_owned(), None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_upn_success() {
        assert_eq!(
            parse_user_principal_name("user@domain.com"),
            Some(("user".to_owned(), "DOMAIN.COM".to_owned()))
        );
    }

    #[test]
    fn parse_upn_success_long() {
        assert_eq!(
            parse_user_principal_name("user@a.domain.company.com"),
            Some(("user".to_owned(), "A.DOMAIN.COMPANY.COM".to_owned()))
        );
    }

    #[test]
    fn parse_upn_success_mixed_caps() {
        assert_eq!(
            parse_user_principal_name("UsEr@CoMPaNy.DOMain.com"),
            Some(("UsEr".to_owned(), "COMPANY.DOMAIN.COM".to_owned()))
        );
    }

    #[test]
    fn parse_upn_success_dot_at_dot() {
        assert_eq!(
            parse_user_principal_name("user.team@domain.com"),
            Some(("user.team".to_owned(), "DOMAIN.COM".to_owned()))
        );
    }

    #[test]
    fn parse_upn_fail() {
        assert_eq!(parse_user_principal_name("user@"), None);
        assert_eq!(parse_user_principal_name("user"), None);
        assert_eq!(parse_user_principal_name("user."), None);
        assert_eq!(parse_user_principal_name("user@company@domain"), None);
        assert_eq!(parse_user_principal_name("user@company@domain.com"), None);
        assert_eq!(parse_user_principal_name("@company.domain"), None);
        assert_eq!(parse_user_principal_name("company.domain"), None);
        assert_eq!(parse_user_principal_name(".company.domain"), None);
    }

    #[test]
    fn parse_upn_trims_whitespace_around_parts() {
        assert_eq!(
            parse_user_principal_name(" user \t@ domain.com "),
            Some(("user".to_owned(), "DOMAIN.COM".to_owned()))
        );
        // Vertical tab is trimmed too, as in base::TRIM_WHITESPACE.
        assert_eq!(parse_user_principal_name("\u{b}@domain"), None);
    }

    #[test]
    fn parse_down_level_logon_name_cases() {
        assert_eq!(
            parse_down_level_logon_name("domain\\user"),
            Some(("user".to_owned(), "DOMAIN".to_owned()))
        );
        assert_eq!(parse_down_level_logon_name("user"), None);
        assert_eq!(parse_down_level_logon_name("\\user"), None);
        assert_eq!(parse_down_level_logon_name("domain\\"), None);
        assert_eq!(parse_down_level_logon_name("domain\\user\\foo"), None);
    }

    #[test]
    fn parse_user_name_cases() {
        assert_eq!(
            parse_user_name("plainusername"),
            Some(("plainusername".to_owned(), None))
        );
        assert_eq!(
            parse_user_name("user@domain.com"),
            Some(("user".to_owned(), Some("DOMAIN.COM".to_owned())))
        );
        assert_eq!(
            parse_user_name("domain\\user"),
            Some(("user".to_owned(), Some("DOMAIN".to_owned())))
        );
        assert_eq!(parse_user_name("user@"), None);
        assert_eq!(parse_user_name("\\user"), None);
    }
}
