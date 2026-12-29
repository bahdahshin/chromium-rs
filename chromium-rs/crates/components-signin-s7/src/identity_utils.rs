// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/identity_manager/identity_utils.{h,cc}`.
//!
//! The username patterns (`RestrictSigninToPattern`) are regular expressions
//! of ICU (`icu::RegexMatcher`). ICU is not in this tree, so the calls that the
//! port makes on it are the traits [`RegexCompiler`] and [`RegexMatcher`],
//! which the caller supplies. Every function that matches a pattern takes the
//! compiler as a parameter. The logic around the matcher is ported in full.
//!
//! Differences from the C++:
//! - Functions that match a pattern take `compiler: &impl RegexCompiler`,
//!   which the C++ gets from ICU. Callers that pass an empty pattern can use
//!   any compiler.
//! - `LOG(ERROR)` of an invalid pattern is not ported. The matcher returns
//!   the error code, and the caller decides what to log.
//! - `IsRestrictSigninToPatternSupported()` is the non-Android branch: it is
//!   `true`, as the C++ returns on Linux.
//! - `IsUsernameAllowedByPatternFromPrefs` is the non-Android build; this port
//!   builds for Linux.
//! - `base::flat_set<GaiaId>` is a `BTreeSet<GaiaId>`. Both are sorted sets of
//!   `GaiaId`s, and `GaiaId` orders by its text, as the C++ operator< does.

use std::collections::BTreeSet;

use components_prefs_s2::pref_service::PrefService;
use components_signin_s1::accounts_in_cookie_jar_info::AccountsInCookieJarInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::signin_pref_names::GOOGLE_SERVICES_USERNAME_PATTERN;
use components_signin_s6::identity_manager::{IdentityManager, IdentityManagerServices};
use google_apis_gaia_s1::gaia_id::GaiaId;

/// `UErrorCode` of a failed regex call. Only the code is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegexError(pub i32);

/// `icu::RegexMatcher`: a compiled pattern that is applied to input.
pub trait RegexMatcher {
    /// `RegexMatcher::pattern().pattern()`: the pattern, as UTF-16.
    fn pattern(&self) -> Vec<u16>;

    /// `reset(input)` and `matches(status)`: true if the whole `input`
    /// matches. `input` is UTF-8, as `icu::UnicodeString::fromUTF8` reads it.
    fn matches(&self, input: &str) -> Result<bool, RegexError>;

    /// `reset(input)` and `find(status)`: true if some part of `input`
    /// matches. `input` is UTF-16, as the pattern of a matcher is.
    fn find(&self, input: &[u16]) -> Result<bool, RegexError>;
}

/// `icu::RegexMatcher::RegexMatcher(pattern, flags, status)`: compiles a
/// pattern. The caller supplies the regex engine.
pub trait RegexCompiler {
    /// The matcher that this compiler makes.
    type Matcher: RegexMatcher;

    /// Compiles `pattern` (UTF-16). `case_insensitive` is
    /// `UREGEX_CASE_INSENSITIVE`. Returns the error code if the pattern is not
    /// a valid regular expression.
    fn compile(&self, pattern: &[u16], case_insensitive: bool)
        -> Result<Self::Matcher, RegexError>;
}

/// `SignedInState`: the sign-in state of the primary account. The values are
/// serialized to WebUI (`sync_browser_proxy.ts`), so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignedInState {
    SignedOut = 0,
    SignedIn = 1,
    Syncing = 2,
    SignInPending = 3,
    WebOnlySignedIn = 4,
    SyncPaused = 5,
}

/// `PrimaryAccountEligibility`: whether an account can become the primary
/// account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrimaryAccountEligibility {
    /// The account can become the primary account.
    Eligible = 0,
    /// A policy does not allow the account.
    NotAllowedByPolicy = 1,
}

/// `GetSignedInState`: the sign-in state of the primary account.
pub fn get_signed_in_state<S: IdentityManagerServices>(
    identity_manager: Option<&IdentityManager<S>>,
) -> SignedInState {
    let Some(identity_manager) = identity_manager else {
        return SignedInState::SignedOut;
    };

    if identity_manager.has_primary_account(ConsentLevel::Sync) {
        return if identity_manager.has_account_with_refresh_token_in_persistent_error_state(
            &identity_manager.get_primary_account_id(ConsentLevel::Sync),
        ) {
            SignedInState::SyncPaused
        } else {
            SignedInState::Syncing
        };
    }

    if identity_manager.has_primary_account(ConsentLevel::Signin) {
        return if identity_manager.has_account_with_refresh_token_in_persistent_error_state(
            &identity_manager.get_primary_account_id(ConsentLevel::Signin),
        ) {
            SignedInState::SignInPending
        } else {
            SignedInState::SignedIn
        };
    }

    if !identity_manager
        .get_accounts_with_refresh_tokens()
        .is_empty()
    {
        return SignedInState::WebOnlySignedIn;
    }

    SignedInState::SignedOut
}

/// `SignedInStateToString`: a human-readable name for `state`.
pub fn signed_in_state_to_string(state: SignedInState) -> String {
    match state {
        SignedInState::SignedOut => "Signed Out",
        SignedInState::SignedIn => "Signed In",
        SignedInState::Syncing => "Syncing",
        SignedInState::SignInPending => "Sign-in Pending",
        SignedInState::WebOnlySignedIn => "Web Only Signed In",
        SignedInState::SyncPaused => "Sync Paused",
    }
    .to_string()
}

/// `CreateUsernamePatternMatcher`: compiles a username pattern. A pattern
/// that starts with `*`, such as `*@foo.com`, gets a `.` in front, because
/// `*@foo.com` is not a valid regular expression. Returns `None` if the
/// pattern does not compile.
fn create_username_pattern_matcher<C: RegexCompiler>(
    compiler: &C,
    pattern: &str,
) -> Option<C::Matcher> {
    let mut utf16_pattern: Vec<u16> = pattern.encode_utf16().collect();
    if utf16_pattern.first() == Some(&u16::from(b'*')) {
        utf16_pattern.insert(0, u16::from(b'.'));
    }
    compiler.compile(&utf16_pattern, true).ok()
}

/// `MatchesUsername`: true if the whole `username` matches the matcher.
fn matches_username<M: RegexMatcher>(username: &str, matcher: &M) -> bool {
    matches!(matcher.matches(username), Ok(true))
}

/// `IsRestrictSigninToPatternSupported`: the non-Android branch, which is
/// `true`.
fn is_restrict_signin_to_pattern_supported() -> bool {
    true
}

/// `GetAppliedUsernamePattern`: the `RestrictSigninToPattern` pattern that
/// applies to primary accounts, or an empty string if none applies. The C++
/// returns a view into `local_state`; this returns a copy.
fn get_applied_username_pattern(local_state: Option<&PrefService>) -> String {
    let Some(local_state) = local_state else {
        return String::new();
    };
    let pattern = local_state.get_string(GOOGLE_SERVICES_USERNAME_PATTERN);
    if pattern.is_empty() || !is_restrict_signin_to_pattern_supported() {
        return String::new();
    }
    pattern
}

/// `IsUsernameAllowedByPattern`: true if `username` matches `pattern`. An
/// empty pattern allows every username. An invalid pattern allows none, so a
/// broken pattern stops sign-in instead of letting every user in.
pub fn is_username_allowed_by_pattern<C: RegexCompiler>(
    compiler: &C,
    username: &str,
    pattern: &str,
) -> bool {
    if pattern.is_empty() {
        return true;
    }
    match create_username_pattern_matcher(compiler, pattern) {
        Some(matcher) => matches_username(username, &matcher),
        None => false,
    }
}

/// The regular expression that a valid username pattern must contain: an
/// `@`, a domain label, a dot (escaped or literal) and a TLD. Written in pieces
/// as the C++ writes them.
const DOMAIN_REGEX: &str = concat!(
    r"[^^*+?()|\s][^@|\s]*@",
    r"[^@\s]+?(?:\\*\.|\[\.\])",
    r"(?:\((?:\?[a-zA-Z]*:)?)*",
    r"(?:[a-zA-Z0-9]{2,}|\.[*+]|",
    r"\[[^\]]+\](?:[*+]|\{[0-9,]+\}|\[[^\]]+\])|",
    r"\\[a-zA-Z](?:[*+]|\{[0-9,]+\}))",
);

/// `IsUsernamePatternValid`: true if `pattern` is empty, or is a valid regular
/// expression that can match standard `user@domain.tld` addresses.
///
/// # Panics
///
/// Panics if the compiler rejects the domain regex (the C++ `CHECK`). That
/// regex is a constant, so this does not happen with a working compiler.
pub fn is_username_pattern_valid<C: RegexCompiler>(compiler: &C, pattern: &str) -> bool {
    if pattern.is_empty() {
        return true;
    }

    let Some(matcher) = create_username_pattern_matcher(compiler, pattern) else {
        return false;
    };

    // Semantic catch-all probe. If `user@example.com` matches, the pattern
    // accepts arbitrary Google account emails (for example `.*`, `.+`, or
    // `.*@example.com`).
    if matches_username("user@example.com", &matcher) {
        return true;
    }

    // The `@` must be preceded by a local-part pattern that is not an anchor
    // (which rejects `@domain.com` and `^@domain.com`), and followed by a
    // domain label, a dot and a literal or wildcard TLD.
    let domain_regex: Vec<u16> = DOMAIN_REGEX.encode_utf16().collect();
    let domain_matcher = match compiler.compile(&domain_regex, true) {
        Ok(domain_matcher) => domain_matcher,
        Err(status) => panic!("CHECK failed: the domain regex is valid: {status:?}"),
    };
    let normalized_pattern = matcher.pattern();
    matches!(domain_matcher.find(&normalized_pattern), Ok(true))
}

/// `IsUsernameAllowedByPatternFromPrefs`: true if `username` is allowed by the
/// pattern in `prefs`. A null `prefs` allows every username.
pub fn is_username_allowed_by_pattern_from_prefs<C: RegexCompiler>(
    compiler: &C,
    prefs: Option<&PrefService>,
    username: &str,
) -> bool {
    let Some(prefs) = prefs else {
        return true;
    };
    is_username_allowed_by_pattern(
        compiler,
        username,
        &prefs.get_string(GOOGLE_SERVICES_USERNAME_PATTERN),
    )
}

/// `GetPrimaryAccountEligibility`: whether an account with `email` can become
/// the primary account. Only `RestrictSigninToPattern` is checked. A null
/// `local_state` makes every account eligible.
pub fn get_primary_account_eligibility<C: RegexCompiler>(
    compiler: &C,
    local_state: Option<&PrefService>,
    email: &str,
) -> PrimaryAccountEligibility {
    let pattern = get_applied_username_pattern(local_state);
    if pattern.is_empty() {
        return PrimaryAccountEligibility::Eligible;
    }
    if email.is_empty() {
        return PrimaryAccountEligibility::NotAllowedByPolicy;
    }
    if is_username_allowed_by_pattern(compiler, email, &pattern) {
        PrimaryAccountEligibility::Eligible
    } else {
        PrimaryAccountEligibility::NotAllowedByPolicy
    }
}

/// `IsPrimaryAccountEligibilityRestrictedByPolicy`: true if a pattern in
/// `local_state` restricts which accounts can become primary.
pub fn is_primary_account_eligibility_restricted_by_policy(
    local_state: Option<&PrefService>,
) -> bool {
    !get_applied_username_pattern(local_state).is_empty()
}

/// `GetAllGaiaIdsForKeyedPreferences`: every account that keeps its
/// account-keyed preferences. These are the accounts in the cookie jar, the
/// primary account and the accounts with refresh tokens.
///
/// # Panics
///
/// Panics if `accounts_in_cookie_jar_info` is not fresh (the C++ `CHECK`).
pub fn get_all_gaia_ids_for_keyed_preferences<S: IdentityManagerServices>(
    identity_manager: Option<&IdentityManager<S>>,
    accounts_in_cookie_jar_info: &AccountsInCookieJarInfo,
) -> BTreeSet<GaiaId> {
    assert!(
        accounts_in_cookie_jar_info.are_accounts_fresh(),
        "the accounts in the cookie jar must be fresh"
    );

    // All accounts in Chrome, signed in and signed out ones in the cookies.
    let mut gaia_ids: BTreeSet<GaiaId> = accounts_in_cookie_jar_info
        .get_all_accounts()
        .iter()
        .map(|listed_account| listed_account.gaia_id.clone())
        .collect();

    // The primary account is kept even if it was removed and is not in the
    // cookie jar.
    if let Some(identity_manager) = identity_manager {
        let primary_account_gaia_id = identity_manager
            .get_primary_account_info(ConsentLevel::Signin)
            .gaia;
        if !primary_account_gaia_id.empty() {
            gaia_ids.insert(primary_account_gaia_id);
        }

        // The accounts with refresh tokens are kept even when they are not in
        // the cookie jar nor the primary account, so that their preferences
        // survive until the account is removed.
        for account in identity_manager.get_accounts_with_refresh_tokens() {
            if !account.gaia.empty() {
                gaia_ids.insert(account.gaia);
            }
        }
    }

    gaia_ids
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A regex engine that must not be asked to compile anything. The tests
    /// that use it have only empty patterns, which never reach the engine.
    struct NoRegex;

    #[derive(Debug)]
    struct NoMatcher;

    impl RegexMatcher for NoMatcher {
        fn pattern(&self) -> Vec<u16> {
            panic!("no pattern is compiled in this test");
        }
        fn matches(&self, _input: &str) -> Result<bool, RegexError> {
            panic!("no pattern is compiled in this test");
        }
        fn find(&self, _input: &[u16]) -> Result<bool, RegexError> {
            panic!("no pattern is compiled in this test");
        }
    }

    impl RegexCompiler for NoRegex {
        type Matcher = NoMatcher;
        fn compile(
            &self,
            _pattern: &[u16],
            _case_insensitive: bool,
        ) -> Result<NoMatcher, RegexError> {
            panic!("no pattern is compiled in this test");
        }
    }

    /// Records the pattern that it is asked to compile, and fails to compile
    /// it. The result of the caller is then `false`.
    struct RecordingRegex {
        compiled: std::cell::RefCell<Vec<Vec<u16>>>,
    }

    impl RegexCompiler for RecordingRegex {
        type Matcher = NoMatcher;
        fn compile(
            &self,
            pattern: &[u16],
            case_insensitive: bool,
        ) -> Result<NoMatcher, RegexError> {
            assert!(case_insensitive, "patterns are case insensitive");
            self.compiled.borrow_mut().push(pattern.to_vec());
            Err(RegexError(1))
        }
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    // Port of `IdentityUtilsTest.SignedInStateToString`.
    #[test]
    fn signed_in_state_to_string_names() {
        assert_eq!(
            signed_in_state_to_string(SignedInState::SignedOut),
            "Signed Out"
        );
        assert_eq!(
            signed_in_state_to_string(SignedInState::SignedIn),
            "Signed In"
        );
        assert_eq!(signed_in_state_to_string(SignedInState::Syncing), "Syncing");
        assert_eq!(
            signed_in_state_to_string(SignedInState::SignInPending),
            "Sign-in Pending"
        );
        assert_eq!(
            signed_in_state_to_string(SignedInState::WebOnlySignedIn),
            "Web Only Signed In"
        );
        assert_eq!(
            signed_in_state_to_string(SignedInState::SyncPaused),
            "Sync Paused"
        );
    }

    #[test]
    fn signed_in_state_values_are_serialized_values() {
        assert_eq!(SignedInState::SignedOut as i32, 0);
        assert_eq!(SignedInState::SignedIn as i32, 1);
        assert_eq!(SignedInState::Syncing as i32, 2);
        assert_eq!(SignedInState::SignInPending as i32, 3);
        assert_eq!(SignedInState::WebOnlySignedIn as i32, 4);
        assert_eq!(SignedInState::SyncPaused as i32, 5);
    }

    // Port of `IdentityUtilsPrimaryAccountEligibilityTest.NullLocalState`.
    #[test]
    fn null_local_state() {
        assert!(!is_primary_account_eligibility_restricted_by_policy(None));
        assert_eq!(
            get_primary_account_eligibility(&NoRegex, None, "user@example.com"),
            PrimaryAccountEligibility::Eligible
        );
    }

    // Port of the empty-pattern cases of `IsUsernameAllowedByPattern`: an
    // empty pattern allows every username, without compiling anything.
    #[test]
    fn empty_pattern_allows_every_username() {
        assert!(is_username_allowed_by_pattern(
            &NoRegex,
            "test@test.com",
            ""
        ));
        assert!(is_username_allowed_by_pattern(&NoRegex, "", ""));
        assert!(is_username_pattern_valid(&NoRegex, ""));
    }

    // An invalid pattern allows no username, and the star of `*@test.com` is
    // turned into `.*@test.com` before compiling, as the C++ does.
    #[test]
    fn wildcard_pattern_gets_a_dot_before_compiling() {
        let recorder = RecordingRegex {
            compiled: std::cell::RefCell::new(Vec::new()),
        };
        assert!(!is_username_allowed_by_pattern(
            &recorder,
            "test@test.com",
            "*@test.com"
        ));
        assert_eq!(*recorder.compiled.borrow(), vec![utf16(".*@test.com")]);
    }

    #[test]
    fn plain_pattern_is_compiled_as_written() {
        let recorder = RecordingRegex {
            compiled: std::cell::RefCell::new(Vec::new()),
        };
        assert!(!is_username_pattern_valid(&recorder, "foo@test.com"));
        assert_eq!(*recorder.compiled.borrow(), vec![utf16("foo@test.com")]);
    }

    /// The pieces of `IsUsernamePatternValid` joined as the C++ joins them.
    /// The parentheses of the joined regex must balance, as they do in the C++.
    #[test]
    fn domain_regex_is_the_joined_cpp_text() {
        let expected = concat!(
            r"[^^*+?()|\s][^@|\s]*@",
            r"[^@\s]+?(?:\\*\.|\[\.\])",
            r"(?:\((?:\?[a-zA-Z]*:)?)*",
            r"(?:[a-zA-Z0-9]{2,}|\.[*+]|",
            r"\[[^\]]+\](?:[*+]|\{[0-9,]+\}|\[[^\]]+\])|",
            r"\\[a-zA-Z](?:[*+]|\{[0-9,]+\}))",
        );
        assert_eq!(DOMAIN_REGEX, expected);
        assert!(DOMAIN_REGEX.is_ascii());
        let mut depth: i32 = 0;
        let mut escaped = false;
        let mut in_class = false;
        for ch in DOMAIN_REGEX.chars() {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if in_class {
                in_class = ch != ']';
            } else if ch == '[' {
                in_class = true;
            } else if ch == '(' {
                depth += 1;
            } else if ch == ')' {
                depth -= 1;
                assert!(depth >= 0, "unbalanced parenthesis");
            }
        }
        assert_eq!(depth, 0);
    }
}
