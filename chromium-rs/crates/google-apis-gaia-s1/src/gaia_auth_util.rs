// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `google_apis/gaia/gaia_auth_util.h` and `google_apis/gaia/gaia_auth_util.cc`:
//! helpers for the email addresses and the URLs of the Gaia service, and for
//! the accounts that the service lists.
//!
//! The parsers and the encoders of the bound token and the multi-login header
//! use protocol buffers from `google_apis/gaia/*.proto`, and the base64url
//! codec of `base`. Neither is in a crate yet, so they are not ported here.

use url_s2::gurl::GURL;
use url_s3::scheme_host_port::SchemeHostPort;

use crate::core_account_id::CoreAccountId;
use crate::gaia_constants;
use crate::gaia_id::GaiaId;
use crate::gaia_urls::{GaiaUrlEnvironment, GaiaUrls};
use crate::google_service_auth_error::InvalidGaiaCredentialsReason;

const GMAIL_DOMAIN: &str = "gmail.com";
const GOOGLE_DOMAIN: &str = "google.com";
const GOOGLEMAIL_DOMAIN: &str = "googlemail.com";

/// The whitespace that `base::TRIM_WHITESPACE` removes.
fn is_trim_whitespace(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0B' | '\x0C' | '\r')
}

/// Canonicalizes an email address. The C++ anonymous-namespace
/// `CanonicalizeEmailImpl()`.
fn canonicalize_email_impl(email_address: &str, change_googlemail_to_gmail: bool) -> String {
    let lower_case_email = email_address.to_ascii_lowercase();
    let mut parts: Vec<String> = lower_case_email
        .split('@')
        .map(|part| part.trim_matches(is_trim_whitespace).to_string())
        .collect();
    if parts.len() != 2 {
        return lower_case_email;
    }
    if change_googlemail_to_gmail && parts[1] == GOOGLEMAIL_DOMAIN {
        parts[1] = GMAIL_DOMAIN.to_string();
    }
    // Only strip '.' for gmail accounts.
    if parts[1] == GMAIL_DOMAIN {
        parts[0] = parts[0].replace('.', "");
    }
    parts.join("@")
}

/// Removes the trailing `.` characters of a host. The C++
/// `base::TrimString(host, ".", base::TRIM_TRAILING)`.
fn trim_trailing_dots(host: &[u8]) -> &[u8] {
    let mut end = host.len();
    while end > 0 && host[end - 1] == b'.' {
        end -= 1;
    }
    &host[..end]
}

/// An account that the Gaia service lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedAccount {
    /// The ID of the account.
    pub id: CoreAccountId,
    /// The canonical email of the account.
    pub email: String,
    /// The Gaia ID of the account.
    pub gaia_id: GaiaId,
    /// The email of the account as the service sent it.
    pub raw_email: String,
    /// The display name of the account.
    pub display_name: String,
    /// The URL of the photo of the account.
    pub photo_url: String,
    /// Whether the session of the account is valid.
    pub valid: bool,
    /// Whether the account is signed out.
    pub signed_out: bool,
    /// Whether the account is verified.
    pub verified: bool,
}

impl Default for ListedAccount {
    /// The C++ default values: the account is valid and verified, and it is not
    /// signed out.
    fn default() -> ListedAccount {
        ListedAccount {
            id: CoreAccountId::default(),
            email: String::new(),
            gaia_id: GaiaId::default(),
            raw_email: String::new(),
            display_name: String::new(),
            photo_url: String::new(),
            valid: true,
            signed_out: false,
            verified: true,
        }
    }
}

/// The credentials of one account of a multi-login request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MultiloginAccountAuthCredentials {
    /// The Gaia ID of the account.
    pub gaia_id: GaiaId,
    /// The token of the account.
    pub token: String,
    /// The token binding assertion of the account.
    pub token_binding_assertion: String,
}

impl MultiloginAccountAuthCredentials {
    /// Creates the credentials of one account. The C++ constructor.
    pub fn new(
        gaia_id: GaiaId,
        token: String,
        token_binding_assertion: String,
    ) -> MultiloginAccountAuthCredentials {
        MultiloginAccountAuthCredentials {
            gaia_id,
            token,
            token_binding_assertion,
        }
    }
}

/// Canonicalizes an email address: lower case, and without the dots of a gmail
/// address. The C++ `CanonicalizeEmail()`.
pub fn canonicalize_email(email_address: &str) -> String {
    canonicalize_email_impl(email_address, false)
}

/// Canonicalizes a domain name: lower case. The C++ `CanonicalizeDomain()`.
pub fn canonicalize_domain(domain: &str) -> String {
    domain.to_ascii_lowercase()
}

/// Adds the gmail domain to an address that has no `@`. The C++
/// `SanitizeEmail()`.
pub fn sanitize_email(email_address: &str) -> String {
    let mut sanitized = email_address.to_string();
    if !sanitized.contains('@') {
        sanitized.push('@');
        sanitized.push_str(GMAIL_DOMAIN);
    }
    sanitized
}

/// Returns true if two email addresses are the same account. The C++
/// `AreEmailsSame()`.
pub fn are_emails_same(email1: &str, email2: &str) -> bool {
    canonicalize_email_impl(&sanitize_email(email1), true)
        == canonicalize_email_impl(&sanitize_email(email2), true)
}

/// Returns the domain of an email address, or an empty string if it has none.
/// The C++ `ExtractDomainName()`. The C++ code reports the error with
/// `DUMP_WILL_BE_NOTREACHED`, which does not stop it.
pub fn extract_domain_name(email_address: &str) -> String {
    if email_address.is_empty() {
        return String::new();
    }
    let email = canonicalize_email(email_address);
    match email.find('@') {
        Some(separator_pos) if separator_pos + 1 < email.len() => {
            email[separator_pos + 1..].to_string()
        }
        _ => String::new(),
    }
}

/// Returns true if the email is an account of google.com. The C++
/// `IsGoogleInternalAccountEmail()`.
pub fn is_google_internal_account_email(email: &str) -> bool {
    extract_domain_name(&sanitize_email(email)) == GOOGLE_DOMAIN
}

/// Returns true if the email is a robot account. The C++
/// `IsGoogleRobotAccountEmail()`.
pub fn is_google_robot_account_email(email: &str) -> bool {
    let domain_name = extract_domain_name(&sanitize_email(email));
    domain_name.ends_with("gserviceaccount.com") || domain_name.ends_with("googleusercontent.com")
}

/// Returns true if `url` has the scheme, host and port of the Gaia origin. The
/// C++ `HasGaiaSchemeHostPort()`, which reads the Gaia origin from
/// `GaiaUrls::GetInstance()`. Here `gaia_urls` is that instance. The C++ `CHECK`s
/// on the origin cannot fail for a `GaiaUrls` built by [`GaiaUrls::new`].
pub fn has_gaia_scheme_host_port<E: GaiaUrlEnvironment>(
    env: &E,
    gaia_urls: &GaiaUrls,
    url: &GURL,
) -> bool {
    let gaia_origin = gaia_urls.gaia_origin();
    let gaia_scheme_host_port = gaia_origin.get_tuple_or_precursor_tuple_if_opaque();
    SchemeHostPort::from_gurl(env, url) == *gaia_scheme_host_port
}

/// Returns true if the host of `url` is the host of the Gaia URL, ignoring a
/// trailing dot. The C++ `HasGaiaHost()`, which reads the Gaia URL from
/// `GaiaUrls::GetInstance()`. Here `gaia_urls` is that instance.
pub fn has_gaia_host<E: GaiaUrlEnvironment>(env: &E, gaia_urls: &GaiaUrls, url: &GURL) -> bool {
    if !url.has_host() {
        return false;
    }
    let gaia_url = gaia_urls.gaia_url(env);
    trim_trailing_dots(url.host()) == trim_trailing_dots(gaia_url.host())
}

/// Returns the invalid-credentials reason for a token binding assertion that
/// failed. The C++ `ClassifyTokenBindingAssertionFailure()`.
pub fn classify_token_binding_assertion_failure(
    token_binding_assertion: &str,
) -> InvalidGaiaCredentialsReason {
    if token_binding_assertion.is_empty()
        || token_binding_assertion == gaia_constants::TOKEN_BINDING_ASSERTION_SENTINEL
    {
        return InvalidGaiaCredentialsReason::CredentialsRejectedByServer;
    }
    if token_binding_assertion == gaia_constants::TOKEN_BINDING_ASSERTION_FAILED_PLACEHOLDER {
        return InvalidGaiaCredentialsReason::TokenBindingAssertionGenerationFailed;
    }
    InvalidGaiaCredentialsReason::TokenBindingAssertionRejectedByServer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonicalize_email_lowercases_and_keeps_dots_of_other_domains() {
        assert_eq!(canonicalize_email("A.B@Example.COM"), "a.b@example.com");
        assert_eq!(
            canonicalize_email("a.b@googlemail.com"),
            "a.b@googlemail.com"
        );
    }

    #[test]
    fn canonicalize_email_strips_dots_of_gmail() {
        assert_eq!(canonicalize_email("A.B.C@Gmail.com"), "abc@gmail.com");
    }

    #[test]
    fn canonicalize_email_trims_the_parts_and_keeps_bad_input() {
        assert_eq!(canonicalize_email(" a @ b.com "), "a@b.com");
        assert_eq!(canonicalize_email("No-At-Sign"), "no-at-sign");
        assert_eq!(canonicalize_email("a@b@c"), "a@b@c");
    }

    #[test]
    fn canonicalize_domain_lowercases() {
        assert_eq!(canonicalize_domain("Example.COM"), "example.com");
    }

    #[test]
    fn sanitize_email_adds_gmail_when_there_is_no_at() {
        assert_eq!(sanitize_email("user"), "user@gmail.com");
        assert_eq!(sanitize_email("user@x.org"), "user@x.org");
    }

    #[test]
    fn emails_are_the_same_with_googlemail_and_gmail_dots() {
        assert!(are_emails_same(
            "user.name@googlemail.com",
            "username@gmail.com"
        ));
        assert!(are_emails_same("user", "user@gmail.com"));
        assert!(!are_emails_same("user@example.com", "user@gmail.com"));
    }

    #[test]
    fn extract_domain_name_returns_the_domain() {
        assert_eq!(extract_domain_name("User@Example.com"), "example.com");
        assert_eq!(extract_domain_name(""), "");
        assert_eq!(extract_domain_name("nodomain@"), "");
    }

    #[test]
    fn google_internal_and_robot_accounts() {
        assert!(is_google_internal_account_email("user@google.com"));
        assert!(!is_google_internal_account_email(
            "user@google.com.evil.org"
        ));
        assert!(is_google_robot_account_email(
            "bot@project.iam.gserviceaccount.com"
        ));
        assert!(is_google_robot_account_email("bot@googleusercontent.com"));
        assert!(!is_google_robot_account_email("user@example.com"));
    }

    #[test]
    fn classify_token_binding_assertion_failure_reasons() {
        assert_eq!(
            classify_token_binding_assertion_failure(""),
            InvalidGaiaCredentialsReason::CredentialsRejectedByServer
        );
        assert_eq!(
            classify_token_binding_assertion_failure("DBSC_CHALLENGE_IF_REQUIRED"),
            InvalidGaiaCredentialsReason::CredentialsRejectedByServer
        );
        assert_eq!(
            classify_token_binding_assertion_failure("SIGNATURE_FAILED"),
            InvalidGaiaCredentialsReason::TokenBindingAssertionGenerationFailed
        );
        assert_eq!(
            classify_token_binding_assertion_failure("other"),
            InvalidGaiaCredentialsReason::TokenBindingAssertionRejectedByServer
        );
    }

    #[test]
    fn listed_account_defaults() {
        let account = ListedAccount::default();
        assert!(account.valid);
        assert!(account.verified);
        assert!(!account.signed_out);
    }
}

#[cfg(test)]
mod unittest_port {
    //! The tests of `gaia_auth_util_unittest.cc` that do not need the URL
    //! parser, the protocol buffers or the base64 codec.

    use super::*;

    #[test]
    fn email_address_no_op() {
        assert_eq!(canonicalize_email("user@what.com"), "user@what.com");
    }

    #[test]
    fn invalid_email_address() {
        assert_eq!(canonicalize_email("user"), "user");
        assert_eq!(canonicalize_email("user@@what.com"), "user@@what.com");
        assert_eq!(canonicalize_email("USER"), "user");
    }

    #[test]
    fn email_address_ignore_caps() {
        assert_eq!(
            canonicalize_email("user@what.com"),
            canonicalize_email("UsEr@what.com")
        );
        assert_eq!(
            canonicalize_email("user@what.com"),
            canonicalize_email("UsEr@what.COM")
        );
    }

    #[test]
    fn email_address_dots_of_other_domains_matter() {
        assert_ne!(
            canonicalize_email("u.ser@what.com"),
            canonicalize_email("UsEr@what.com")
        );
        assert_eq!(
            canonicalize_email("u.ser@what.com"),
            canonicalize_email("U.sEr@what.com")
        );
    }

    #[test]
    fn email_address_ignore_dots_of_gmail() {
        assert_eq!(
            canonicalize_email("us.er@gmail.com"),
            canonicalize_email("UsEr@gmail.com")
        );
        assert_eq!(
            canonicalize_email("user@gmail.com"),
            canonicalize_email("US.ER@GMAIL.COM")
        );
        assert_eq!(
            canonicalize_email("u.ser@gmail.com"),
            canonicalize_email("Us.E.r@gmail.com")
        );
        assert_eq!(
            canonicalize_email("use.r@gmail.com"),
            canonicalize_email("Us....E.r@gmail.com")
        );
        assert_ne!(
            canonicalize_email("who@what.com"),
            canonicalize_email("Us....E.r@what.com")
        );
    }

    #[test]
    fn googlemail_not_canonicalized_to_gmail() {
        assert_eq!(
            canonicalize_email("user@googlemail.com"),
            "user@googlemail.com"
        );
    }

    #[test]
    fn canonicalize_domain_test() {
        assert_eq!(canonicalize_domain("example.com"), "example.com");
        assert_eq!(canonicalize_domain("EXAMPLE.cOm"), "example.com");
    }

    #[test]
    fn extract_domain_name_test() {
        assert_eq!(extract_domain_name("who@example.com"), "example.com");
        assert_eq!(extract_domain_name("who@EXAMPLE.cOm"), "example.com");
    }

    #[test]
    fn is_google_internal_account_email_test() {
        assert!(is_google_internal_account_email("hello@google.com"));
        assert!(!is_google_internal_account_email("internal@gmail.com"));
        assert!(!is_google_internal_account_email(" "));
    }

    #[test]
    fn sanitize_missing_and_existing_domain() {
        assert_eq!(sanitize_email("nodomain"), "nodomain@gmail.com");
        assert_eq!(sanitize_email("test@example.com"), "test@example.com");
    }

    #[test]
    fn are_emails_same_test() {
        assert!(are_emails_same("foo", "foo"));
        assert!(are_emails_same("foo", "foo@gmail.com"));
        assert!(are_emails_same("foo@gmail.com", "Foo@Gmail.com"));
        assert!(!are_emails_same("foo@gmail.com", "foo@othermail.com"));
        assert!(!are_emails_same("user@gmail.com", "foo@gmail.com"));
    }

    #[test]
    fn is_google_robot_account_email_test() {
        assert!(!is_google_robot_account_email(""));
        assert!(!is_google_robot_account_email("foo"));
        assert!(!is_google_robot_account_email("1234567890"));
        assert!(!is_google_robot_account_email("foo@gmail.com"));
        assert!(!is_google_robot_account_email("system.gserviceaccount.com"));
        assert!(is_google_robot_account_email(
            "foo@system.gserviceaccount.com"
        ));
        assert!(is_google_robot_account_email(
            "foo@system.googleusercontent.com"
        ));
        assert!(is_google_robot_account_email(
            "foo@System.Gserviceaccount.com"
        ));
        assert!(is_google_robot_account_email(
            "foo@System.Googleusercontent.com"
        ));
    }

    #[test]
    fn gmail_and_googlemail_are_same() {
        assert!(are_emails_same("foo@gmail.com", "foo@googlemail.com"));
        assert!(!are_emails_same("bar@gmail.com", "foo@googlemail.com"));
    }

    #[test]
    fn classify_token_binding_assertion_failure_test() {
        assert_eq!(
            classify_token_binding_assertion_failure("DBSC_CHALLENGE_IF_REQUIRED"),
            InvalidGaiaCredentialsReason::CredentialsRejectedByServer
        );
        assert_eq!(
            classify_token_binding_assertion_failure("SIGNATURE_FAILED"),
            InvalidGaiaCredentialsReason::TokenBindingAssertionGenerationFailed
        );
        assert_eq!(
            classify_token_binding_assertion_failure("signed_assertion"),
            InvalidGaiaCredentialsReason::TokenBindingAssertionRejectedByServer
        );
    }
}
