// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Normalizes and splits signaling IDs ("email" or "email/resource").

use chromium_base::strings::trim_ascii_whitespace;

/// Prefix of the resource part of an FTL signaling ID.
pub const FTL_RESOURCE_PREFIX: &str = "chromoting_ftl_";

const GMAIL_DOMAIN: &str = "gmail.com";
const GOOGLEMAIL_DOMAIN: &str = "googlemail.com";

/// Normalizes `id`. If `id` is an FTL ID then the email part is
/// canonicalized. Otherwise it only lower-cases the ASCII letters of the
/// email part.
pub fn normalize_signaling_id(id: &str) -> String {
    let mut email = String::new();
    let mut resource = String::new();
    if split_signaling_id_resource(id, Some(&mut email), Some(&mut resource)) {
        let normalized_email = if resource.starts_with(FTL_RESOURCE_PREFIX) {
            get_canonical_email(&email)
        } else {
            email.to_ascii_lowercase()
        };
        return format!("{normalized_email}/{resource}");
    }
    email.to_ascii_lowercase()
}

/// Returns the canonical form of `email`. This only works for an email
/// address, not for a full signaling ID.
///
/// Canonicalizes by:
///   * changing to lowercase
///   * removing all dots if this is a gmail.com or googlemail.com domain
///   * normalizing the domain googlemail.com to gmail.com
pub fn get_canonical_email(email: &str) -> String {
    // The C++ code DCHECKs that `email` has no '/'. Release builds do not
    // check it, so the input is handled the same way here.
    let canonical_email = trim_ascii_whitespace(&email.to_ascii_lowercase()).to_string();

    // A missing '@' is logged as an error in the C++ code. The address is
    // returned unchanged, apart from the lower-casing and trimming above.
    let Some((username, domain)) = canonical_email.split_once('@') else {
        return canonical_email;
    };

    if domain == GMAIL_DOMAIN || domain == GOOGLEMAIL_DOMAIN {
        // GMail and GoogleMail ignore dots, whereas other domains may not.
        let username: String = username.chars().filter(|&c| c != '.').collect();
        return format!("{username}@{GMAIL_DOMAIN}");
    }

    canonical_email
}

/// Splits a signaling ID into an email and a resource suffix. Either `email`
/// or `resource` may be `None`. If `full_id` is already an email address,
/// `resource` is set to the empty string. Returns true if `full_id` has a
/// resource, false if not.
///
/// For example:
///   "user@domain/resource" -> "user@domain", "resource", true
///   "user@domain"          -> "user@domain", "",         false
pub fn split_signaling_id_resource(
    full_id: &str,
    email: Option<&mut String>,
    resource: Option<&mut String>,
) -> bool {
    let Some((head, tail)) = full_id.split_once('/') else {
        if let Some(email) = email {
            *email = full_id.to_string();
        }
        if let Some(resource) = resource {
            resource.clear();
        }
        return false;
    };

    if let Some(email) = email {
        *email = head.to_string();
    }
    if let Some(resource) = resource {
        *resource = tail.to_string();
    }
    true
}

/// Returns whether `signaling_id` is a valid FTL signaling ID. The resource
/// must be the FTL prefix followed by a lower-case canonical UUID.
pub fn is_valid_ftl_signaling_id(signaling_id: &str) -> bool {
    let mut email = String::new();
    let mut resource = String::new();
    if !split_signaling_id_resource(signaling_id, Some(&mut email), Some(&mut resource)) {
        return false;
    }
    let Some(registration_id) = resource.strip_prefix(FTL_RESOURCE_PREFIX) else {
        return false;
    };
    is_lowercase_canonical_uuid(registration_id)
}

/// Accepts exactly the form `xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`, with
/// lower-case hexadecimal digits. This is `base::Uuid::ParseLowercase()`.
fn is_lowercase_canonical_uuid(text: &str) -> bool {
    const UUID_LENGTH: usize = 36;
    let bytes = text.as_bytes();
    if bytes.len() != UUID_LENGTH {
        return false;
    }
    bytes.iter().enumerate().all(|(i, &b)| {
        if matches!(i, 8 | 13 | 18 | 23) {
            b == b'-'
        } else {
            b.is_ascii_digit() || (b'a'..=b'f').contains(&b)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_ids() {
        assert_eq!(normalize_signaling_id("USER@DOMAIN.com"), "user@domain.com");
        assert_eq!(normalize_signaling_id("user@domain.com"), "user@domain.com");
        assert_eq!(
            normalize_signaling_id("USER@DOMAIN.com/RESOURCE"),
            "user@domain.com/RESOURCE"
        );
        assert_eq!(
            normalize_signaling_id("USER@DOMAIN.com/"),
            "user@domain.com/"
        );

        // Jabber ID normalization
        assert_eq!(
            normalize_signaling_id("User.Mixed.Case@GOOGLEMAIL.com/RESOURCE"),
            "user.mixed.case@googlemail.com/RESOURCE"
        );

        // FTL ID normalization
        assert_eq!(
            normalize_signaling_id("USER@DOMAIN.com/chromoting_ftl_abc123"),
            "user@domain.com/chromoting_ftl_abc123"
        );
        assert_eq!(
            normalize_signaling_id("  USER@DOMAIN.com/chromoting_ftl_abc123"),
            "user@domain.com/chromoting_ftl_abc123"
        );
        assert_eq!(
            normalize_signaling_id("User.Mixed.Case@GMAIL.com/chromoting_ftl_abc123"),
            "usermixedcase@gmail.com/chromoting_ftl_abc123"
        );
        assert_eq!(
            normalize_signaling_id("User.Mixed.Case@GOOGLEMAIL.com/chromoting_ftl_abc123"),
            "usermixedcase@gmail.com/chromoting_ftl_abc123"
        );
        assert_eq!(
            normalize_signaling_id("User.Mixed.Case@DOMAIN.com/chromoting_ftl_abc123"),
            "user.mixed.case@domain.com/chromoting_ftl_abc123"
        );
        assert_eq!(
            normalize_signaling_id("  Invalid.User/chromoting_ftl_abc123"),
            "invalid.user/chromoting_ftl_abc123"
        );
        assert_eq!(
            normalize_signaling_id("  Invalid.User@/chromoting_ftl_abc123"),
            "invalid.user@/chromoting_ftl_abc123"
        );
        assert_eq!(
            normalize_signaling_id("@googlemail.com/chromoting_ftl_abc123"),
            "@gmail.com/chromoting_ftl_abc123"
        );

        // Corp ID normalization.
        assert_eq!(
            normalize_signaling_id("USER@corp.google.com/some-uuid"),
            "user@corp.google.com/some-uuid"
        );
        assert_eq!(
            normalize_signaling_id("uuid@TYPE.corp.google.com"),
            "uuid@type.corp.google.com"
        );
        assert_eq!(
            normalize_signaling_id("uuid@TYPE.corp.google.com/resource"),
            "uuid@type.corp.google.com/resource"
        );
    }

    #[test]
    fn splits_resource() {
        let mut email = String::new();
        let mut resource_suffix = String::new();

        assert!(split_signaling_id_resource(
            "user@domain/resource",
            None,
            None
        ));
        assert!(split_signaling_id_resource(
            "user@domain/resource",
            Some(&mut email),
            Some(&mut resource_suffix)
        ));
        assert_eq!(email, "user@domain");
        assert_eq!(resource_suffix, "resource");

        assert!(!split_signaling_id_resource("user@domain", None, None));
        assert!(!split_signaling_id_resource(
            "user@domain",
            Some(&mut email),
            Some(&mut resource_suffix)
        ));
        assert_eq!(email, "user@domain");
        assert_eq!(resource_suffix, "");
    }

    #[test]
    fn canonicalizes_email() {
        assert_eq!(get_canonical_email("USER@GMAIL.COM"), "user@gmail.com");
        assert_eq!(
            get_canonical_email("user.name@googlemail.com"),
            "username@gmail.com"
        );
        assert_eq!(
            get_canonical_email("  user@DOMAIN.com  "),
            "user@domain.com"
        );
        assert_eq!(get_canonical_email("no_at_symbol"), "no_at_symbol");
    }

    #[test]
    fn validates_ftl_ids() {
        assert!(is_valid_ftl_signaling_id(
            "user@gmail.com/chromoting_ftl_f6b43f10-566e-11e9-8647-d663bd873d93"
        ));
        assert!(!is_valid_ftl_signaling_id("user@gmail.com"));
        assert!(!is_valid_ftl_signaling_id(
            "user@gmail.com/not_ftl_resource"
        ));
        assert!(!is_valid_ftl_signaling_id(
            "user@gmail.com/chromoting_ftl_invalid_uuid"
        ));
    }

    #[test]
    fn uuid_must_be_lowercase_canonical() {
        // Upper-case hex is rejected by the lower-case parser.
        assert!(!is_valid_ftl_signaling_id(
            "user@gmail.com/chromoting_ftl_F6B43F10-566E-11E9-8647-D663BD873D93"
        ));
        // Hyphens must be at positions 8, 13, 18 and 23.
        assert!(!is_valid_ftl_signaling_id(
            "user@gmail.com/chromoting_ftl_f6b43f10566e-11e9-8647-d663bd873d93"
        ));
    }
}
