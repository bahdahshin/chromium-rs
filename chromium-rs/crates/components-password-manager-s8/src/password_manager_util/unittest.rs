// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `password_manager_util_unittest.cc`, for the functions that take
//! plain data. The fixtures that use the client, driver, store and form
//! manager fakes are in the other modules of this test tree.

mod fakes;
mod fixture_tests;

use super::*;
use chromium_base::time::TimeDelta;
use components_password_manager_s1::browser::password_string::PasswordString;
use components_password_manager_s4::browser::password_form::Scheme;
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest as Digest;
use components_password_manager_s4::browser::password_store::password_form_converters::{
    clone_stored_credential, from_password_form, to_password_form, to_password_forms_from_slice,
};
use net_base_s1::registry_controlled_domain::RuleList;
use third_party_api::icu::Idna;
use url_parse_s1::{gurl, Url};
use url_s3::scheme_host_port::SchemeHostPort;

pub(super) const TEST_ANDROID_REALM: &str = "android://hash@com.example.beta.android";
pub(super) const TEST_FEDERATION_URL: &str = "https://google.com/";
pub(super) const TEST_PROXY_ORIGIN: &str = "http://proxy.com/";
pub(super) const TEST_PROXY_SIGNON_REALM: &str = "proxy.com/realm";
pub(super) const TEST_URL: &str = "https://example.com/login/";

/// `Idna` that maps every host to itself, as the tests need no punycode.
pub(super) struct AsciiIdna;

impl Idna for AsciiIdna {
    fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
        Some(host.to_vec())
    }
}

/// Runs `f` with a `UrlEnv` whose public suffixes are the ones the tests use.
pub(super) fn with_env<R>(f: impl FnOnce(&UrlEnv<'_>) -> R) -> R {
    let idna = AsciiIdna;
    let rules = RuleList::new(&["com", "org", "example"], &[]);
    let env = UrlEnv::new(&idna, &rules);
    f(&env)
}

/// The UTF-16 text of `text`, as the `u"..."` literals of the C++ tests.
pub(super) fn u(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

pub(super) fn pw(text: &str) -> PasswordString {
    PasswordString::new(u(text))
}

/// `GetTestAndroidCredential()`.
pub(super) fn test_android_credential() -> PasswordForm {
    PasswordForm {
        scheme: Scheme::Html,
        url: gurl(TEST_ANDROID_REALM),
        signon_realm: TEST_ANDROID_REALM.to_string(),
        username_value: u("Username"),
        password_value: pw("12345"),
        ..PasswordForm::default()
    }
}

/// `GetTestCredential()`.
pub(super) fn test_credential() -> PasswordForm {
    PasswordForm {
        scheme: Scheme::Html,
        url: gurl(TEST_URL),
        // `url.DeprecatedGetOriginAsURL().spec()` of `TEST_URL`.
        signon_realm: "https://example.com/".to_string(),
        username_value: u("Username"),
        password_value: pw("12345"),
        match_type: Some(MatchType::EXACT),
        ..PasswordForm::default()
    }
}

/// `GetTestProxyCredential()`.
pub(super) fn test_proxy_credential() -> PasswordForm {
    PasswordForm {
        scheme: Scheme::Basic,
        url: gurl(TEST_PROXY_ORIGIN),
        signon_realm: TEST_PROXY_SIGNON_REALM.to_string(),
        username_value: u("Username"),
        password_value: pw("12345"),
        ..PasswordForm::default()
    }
}

/// `MakeStoredCredential` with the default match type of the C++ test.
pub(super) fn make_stored_credential(
    username: &str,
    password: &str,
    store: Store,
    match_type: MatchType,
) -> StoredCredential {
    StoredCredential {
        username_value: u(username),
        password_value: pw(password),
        in_store: store,
        match_type: Some(match_type),
        ..StoredCredential::default()
    }
}

/// `FromPasswordForm(GetTestCredential())`, the stored form of the test.
pub(super) fn stored_test_credential() -> StoredCredential {
    from_password_form(test_credential())
}

/// The element of `items` at `index`. Panics if there is none.
pub(super) fn at<T>(items: &[T], index: usize) -> &T {
    match items.get(index) {
        Some(item) => item,
        None => panic!("no item at index {index}"),
    }
}

/// Whether `actual` points at `expected`, as the C++ `EXPECT_EQ` on pointers.
fn is_same(actual: Option<&StoredCredential>, expected: &StoredCredential) -> bool {
    actual.is_some_and(|actual| std::ptr::eq(actual, expected))
}

/// `GetMatchForUpdating(parsed, credentials)`, with the default for
/// `username_updated_in_bubble`.
fn matched<'a>(
    parsed: &PasswordForm,
    credentials: &[&'a StoredCredential],
) -> Option<&'a StoredCredential> {
    get_match_for_updating(parsed, credentials, false)
}

#[test]
fn get_signon_realm_with_protocol_excluded_starts_after_the_scheme() {
    let http_form = PasswordForm {
        url: gurl("http://www.google.com/page-1/"),
        signon_realm: "http://www.google.com/".to_string(),
        ..PasswordForm::default()
    };
    assert_eq!(
        get_signon_realm_with_protocol_excluded(&http_form),
        "www.google.com/"
    );

    let https_form = PasswordForm {
        url: gurl("https://www.google.com/page-1/"),
        signon_realm: "https://www.google.com/".to_string(),
        ..PasswordForm::default()
    };
    assert_eq!(
        get_signon_realm_with_protocol_excluded(&https_form),
        "www.google.com/"
    );

    let federated_form = PasswordForm {
        url: gurl("http://localhost:8000/"),
        signon_realm: "federation://localhost/accounts.federation.com".to_string(),
        ..PasswordForm::default()
    };
    assert_eq!(
        get_signon_realm_with_protocol_excluded(&federated_form),
        "localhost/accounts.federation.com"
    );
}

#[test]
fn get_match_type_android() {
    let mut form = test_android_credential();
    form.match_type = Some(MatchType::AFFILIATED);
    assert_eq!(get_match_type_of_form(&form), GetLoginMatchType::Affiliated);
}

#[test]
fn get_match_type_web() {
    let mut form = test_credential();

    form.match_type = Some(MatchType::EXACT);
    assert_eq!(get_match_type_of_form(&form), GetLoginMatchType::Exact);

    form.match_type = Some(MatchType::PSL | MatchType::AFFILIATED);
    assert_eq!(get_match_type_of_form(&form), GetLoginMatchType::Affiliated);

    form.match_type = Some(MatchType::AFFILIATED);
    assert_eq!(get_match_type_of_form(&form), GetLoginMatchType::Affiliated);

    form.match_type = Some(MatchType::PSL);
    assert_eq!(get_match_type_of_form(&form), GetLoginMatchType::Psl);

    form.match_type = Some(MatchType::GROUPED);
    assert_eq!(get_match_type_of_form(&form), GetLoginMatchType::Grouped);
}

/// One match of the `FindBestMatches` table: `TestMatch` of the C++ test.
struct TestMatch {
    match_type: MatchType,
    date_last_used: Time,
    username: &'static str,
    signon_realm: &'static str,
}

/// One row of the `FindBestMatches` table: `TestCase` of the C++ test.
struct BestMatchesCase {
    description: &'static str,
    matches: Vec<TestMatch>,
    /// `None` is the `kNotFound` of the C++ table.
    expected_preferred_match_index: Option<usize>,
    expected_best_matches_indices: Vec<(&'static str, usize)>,
}

fn test_match(
    match_type: MatchType,
    date_last_used: Time,
    username: &'static str,
    signon_realm: &'static str,
) -> TestMatch {
    TestMatch {
        match_type,
        date_last_used,
        username,
        signon_realm,
    }
}

#[test]
fn find_best_matches_table() {
    // The C++ test uses `base::Time::Now()`. A fixed time gives the same
    // ordering, with a day between the values.
    let now = Time::UNIX_EPOCH + TimeDelta::from_days(20_000);
    let yesterday = now - TimeDelta::from_days(1);
    let two_days_ago = now - TimeDelta::from_days(2);
    let android = TEST_ANDROID_REALM;
    let web = TEST_URL;
    let exact = MatchType::EXACT;
    let psl = MatchType::PSL;
    let affiliated = MatchType::AFFILIATED;

    let test_cases = vec![
        BestMatchesCase {
            description: "Empty matches",
            matches: vec![],
            expected_preferred_match_index: None,
            expected_best_matches_indices: vec![],
        },
        BestMatchesCase {
            description: "1 exact match",
            matches: vec![test_match(exact, now, "u", web)],
            expected_preferred_match_index: Some(0),
            expected_best_matches_indices: vec![("u", 0)],
        },
        BestMatchesCase {
            description: "1 psl match",
            matches: vec![test_match(psl, now, "u", web)],
            expected_preferred_match_index: Some(0),
            expected_best_matches_indices: vec![("u", 0)],
        },
        BestMatchesCase {
            description: "2 matches with the same username",
            matches: vec![
                test_match(exact, now, "u", web),
                test_match(exact, yesterday, "u", web),
            ],
            expected_preferred_match_index: Some(0),
            expected_best_matches_indices: vec![("u", 0)],
        },
        BestMatchesCase {
            description: "2 matches with different usernames, most recently used taken",
            matches: vec![
                test_match(exact, now, "u1", web),
                test_match(exact, yesterday, "u2", web),
            ],
            expected_preferred_match_index: Some(0),
            expected_best_matches_indices: vec![("u1", 0), ("u2", 1)],
        },
        BestMatchesCase {
            description: "2 matches with different usernames, exact match taken",
            matches: vec![
                test_match(exact, yesterday, "u1", web),
                test_match(psl, now, "u2", web),
            ],
            expected_preferred_match_index: Some(0),
            expected_best_matches_indices: vec![("u1", 0), ("u2", 1)],
        },
        BestMatchesCase {
            description: "8 matches, 3 usernames",
            matches: vec![
                test_match(exact, yesterday, "u2", web),
                test_match(psl, yesterday, "u3", web),
                test_match(psl, yesterday, "u1", web),
                test_match(exact, two_days_ago, "u3", web),
                test_match(psl, now, "u1", web),
                test_match(exact, now, "u2", web),
                test_match(psl, yesterday, "u3", web),
                test_match(exact, two_days_ago, "u1", web),
            ],
            expected_preferred_match_index: Some(5),
            expected_best_matches_indices: vec![("u1", 7), ("u2", 5), ("u3", 3)],
        },
        BestMatchesCase {
            description: "Affiliated Android app and exact matches, exact match taken",
            matches: vec![
                TestMatch {
                    match_type: affiliated,
                    date_last_used: now,
                    username: "uAndroid",
                    signon_realm: android,
                },
                test_match(exact, yesterday, "uExact", web),
            ],
            expected_preferred_match_index: Some(1),
            expected_best_matches_indices: vec![("uExact", 1), ("uAndroid", 0)],
        },
        BestMatchesCase {
            description:
                "Affiliated Android app and affiliated website matches, most recently used taken",
            matches: vec![
                TestMatch {
                    match_type: affiliated,
                    date_last_used: yesterday,
                    username: "uAffiliatedAndroid",
                    signon_realm: android,
                },
                test_match(affiliated, now, "uAffiliatedWebsite", web),
            ],
            expected_preferred_match_index: Some(1),
            expected_best_matches_indices: vec![
                ("uAffiliatedWebsite", 1),
                ("uAffiliatedAndroid", 0),
            ],
        },
    ];

    for test_case in &test_cases {
        let matches: Vec<StoredCredential> = test_case
            .matches
            .iter()
            .map(|test_match| StoredCredential {
                match_type: Some(test_match.match_type),
                signon_realm: test_match.signon_realm.to_string(),
                date_last_used: test_match.date_last_used,
                username_value: u(test_match.username),
                ..StoredCredential::default()
            })
            .collect();
        // FindBestMatches sorts its parameter, so it gets a copy.
        let mut copy_matches: Vec<StoredCredential> =
            matches.iter().map(clone_stored_credential).collect();
        let best_matches = find_best_matches(&mut copy_matches);

        let Some(expected_index) = test_case.expected_preferred_match_index else {
            assert!(best_matches.is_empty(), "{}", test_case.description);
            continue;
        };
        let Some(preferred_match) = best_matches.first() else {
            panic!("{}: no best match", test_case.description);
        };
        assert_eq!(
            at(&matches, expected_index),
            preferred_match,
            "{}",
            test_case.description
        );
        assert_eq!(
            test_case.expected_best_matches_indices.len(),
            best_matches.len(),
            "{}",
            test_case.description
        );
        for best_match in &best_matches {
            let username = String::from_utf16_lossy(&best_match.username_value);
            let Some((_, expected)) = test_case
                .expected_best_matches_indices
                .iter()
                .find(|(name, _)| *name == username)
            else {
                panic!(
                    "{}: unexpected best match {username}",
                    test_case.description
                );
            };
            let actual = matches
                .iter()
                .position(|candidate| candidate == best_match)
                .unwrap_or(matches.len());
            assert_eq!(*expected, actual, "{}", test_case.description);
        }
    }
}

#[test]
fn find_best_matches_in_profile_and_account_stores() {
    let username1 = u("Username1");
    let password1 = "Password1";
    let username2 = u("Username2");
    let password2 = "Password2";

    let base_form = StoredCredential {
        match_type: Some(MatchType::EXACT),
        date_last_used: Time::UNIX_EPOCH + TimeDelta::from_days(20_000),
        ..StoredCredential::default()
    };

    // The same credentials in the account and the profile store.
    let mut account_form1 = clone_stored_credential(&base_form);
    account_form1.username_value = username1.clone();
    account_form1.password_value = pw(password1);
    account_form1.in_store = Store::ACCOUNT_STORE;
    let mut profile_form1 = clone_stored_credential(&account_form1);
    profile_form1.in_store = Store::PROFILE_STORE;

    // The same username in both stores, with different passwords.
    let mut account_form2 = clone_stored_credential(&base_form);
    account_form2.username_value = username2.clone();
    account_form2.password_value = pw(password1);
    account_form2.in_store = Store::ACCOUNT_STORE;
    let mut profile_form2 = clone_stored_credential(&account_form2);
    profile_form2.password_value = pw(password2);
    profile_form2.in_store = Store::PROFILE_STORE;

    let mut expected_account_form1 = to_password_form(&account_form1);
    expected_account_form1.in_store = Store::PROFILE_STORE | Store::ACCOUNT_STORE;
    let expected_account_form2 = to_password_form(&account_form2);
    let expected_profile_form1 = to_password_form(&profile_form1);
    let expected_profile_form2 = to_password_form(&profile_form2);

    let mut matches = vec![account_form1, profile_form1, account_form2, profile_form2];
    let best_matches = find_best_matches(&mut matches);
    let best_forms = to_password_forms_from_slice(&best_matches);

    assert_eq!(best_matches.len(), 3);
    assert!(best_forms.contains(&expected_account_form1));
    assert!(best_forms.contains(&expected_account_form2));
    assert!(!best_forms.contains(&expected_profile_form1));
    assert!(best_forms.contains(&expected_profile_form2));
}

#[test]
fn get_match_for_updating_match_username() {
    let stored = stored_test_credential();
    let mut parsed = test_credential();
    parsed.password_value = pw("new_password");
    assert!(is_same(matched(&parsed, &[&stored]), &stored));
}

#[test]
fn get_match_for_updating_reject_unknown_username() {
    let stored = stored_test_credential();
    let mut parsed = test_credential();
    parsed.username_value = u("other_username");
    assert!(matched(&parsed, &[&stored]).is_none());
}

#[test]
fn get_match_for_updating_federated_credential() {
    let stored = stored_test_credential();
    let mut parsed = test_credential();
    parsed.password_value = PasswordString::default();
    parsed.federation_origin =
        SchemeHostPort::from_gurl(&Url::default(), &gurl(TEST_FEDERATION_URL));
    assert!(matched(&parsed, &[&stored]).is_none());
}

#[test]
fn get_match_for_updating_match_username_psl() {
    let mut stored = stored_test_credential();
    stored.match_type = Some(MatchType::PSL);
    let parsed = test_credential();
    assert!(is_same(matched(&parsed, &[&stored]), &stored));
}

#[test]
fn get_match_for_updating_match_username_psl_another_password() {
    let mut stored = stored_test_credential();
    stored.match_type = Some(MatchType::PSL);
    let mut parsed = test_credential();
    parsed.password_value = pw("new_password");
    assert!(matched(&parsed, &[&stored]).is_none());
}

#[test]
fn get_match_for_updating_password_change_credential_psl_another_password() {
    let mut stored = stored_test_credential();
    stored.match_type = Some(MatchType::PSL);
    let mut parsed = test_credential();
    parsed.password_value = pw("new_password");
    parsed.r#type = Type::ChangeSubmission;
    assert!(is_same(matched(&parsed, &[&stored]), &stored));
}

#[test]
fn get_match_for_updating_password_change_credential_grouped_another_password() {
    let mut stored = stored_test_credential();
    stored.match_type = Some(MatchType::GROUPED);
    let mut parsed = test_credential();
    parsed.password_value = pw("new_password");
    parsed.r#type = Type::ChangeSubmission;
    assert!(matched(&parsed, &[&stored]).is_none());
}

#[test]
fn get_match_for_updating_match_username_psl_new_password_known() {
    let mut stored = stored_test_credential();
    stored.match_type = Some(MatchType::PSL);
    let mut parsed = test_credential();
    parsed.new_password_value = parsed.password_value.clone();
    parsed.password_value.clear();
    assert!(is_same(matched(&parsed, &[&stored]), &stored));
}

#[test]
fn get_match_for_updating_match_username_psl_new_password_unknown() {
    let mut stored = stored_test_credential();
    stored.match_type = Some(MatchType::PSL);
    let mut parsed = test_credential();
    parsed.new_password_value = pw("new_password");
    parsed.password_value.clear();
    assert!(matched(&parsed, &[&stored]).is_none());
}

#[test]
fn get_match_for_updating_empty_username_find_by_password() {
    let stored = stored_test_credential();
    let mut parsed = test_credential();
    parsed.username_value.clear();
    assert!(is_same(matched(&parsed, &[&stored]), &stored));
}

#[test]
fn get_match_for_updating_empty_username_find_by_password_psl() {
    let mut stored = stored_test_credential();
    stored.match_type = Some(MatchType::PSL);
    let mut parsed = test_credential();
    parsed.username_value.clear();
    assert!(is_same(matched(&parsed, &[&stored]), &stored));
}

#[test]
fn get_match_for_updating_empty_username_cmapi() {
    let stored = stored_test_credential();
    let mut parsed = test_credential();
    parsed.username_value.clear();
    parsed.r#type = Type::Api;
    // The Credential Management API means an empty username on purpose, so no
    // other heuristic is tried.
    assert!(matched(&parsed, &[&stored]).is_none());
}

#[test]
fn get_match_for_updating_empty_username_pick_first() {
    let mut stored1 = stored_test_credential();
    stored1.username_value = u("Adam");
    stored1.password_value = pw("Adam_password");
    let mut stored2 = stored_test_credential();
    stored2.username_value = u("Ben");
    stored2.password_value = pw("Ben_password");
    let mut stored3 = stored_test_credential();
    stored3.username_value = u("Cindy");
    stored3.password_value = pw("Cindy_password");
    let mut parsed = test_credential();
    parsed.username_value.clear();
    // The first credential is picked, which is arbitrary.
    assert!(is_same(
        matched(&parsed, &[&stored3, &stored2, &stored1]),
        &stored3
    ));
}

#[test]
fn get_match_for_updating_empty_username_prefer_matching_password_and_rank() {
    let now = Time::UNIX_EPOCH + TimeDelta::from_days(20_000);
    let yesterday = now - TimeDelta::from_days(1);

    let mut stored1 = stored_test_credential();
    stored1.username_value = u("MyUsername");
    stored1.password_value = pw("MyPassword2");
    stored1.date_last_used = yesterday;
    stored1.match_type = Some(MatchType::EXACT);

    let mut stored2 = stored_test_credential();
    stored2.username_value = Vec::new();
    stored2.password_value = pw("MyPassword1");
    stored2.date_last_used = yesterday;
    stored2.match_type = Some(MatchType::EXACT);

    let mut stored3 = stored_test_credential();
    stored3.username_value = u("OtherUsername");
    stored3.password_value = pw("MyPassword2");
    stored3.date_last_used = now;
    stored3.match_type = Some(MatchType::EXACT);

    let mut parsed = test_credential();
    parsed.username_value.clear();
    parsed.password_value = pw("MyPassword2");

    // stored3 has the same match type as stored1 but is newer.
    assert!(is_same(
        matched(&parsed, &[&stored1, &stored2, &stored3]),
        &stored3
    ));

    // stored1 is an exact match and stored3 is a PSL match, so stored1 wins
    // even though stored3 is newer.
    stored3.match_type = Some(MatchType::PSL);
    assert!(is_same(
        matched(&parsed, &[&stored1, &stored2, &stored3]),
        &stored1
    ));
}

#[test]
fn get_match_for_updating_empty_username_manual_input_new_password() {
    let mut stored = stored_test_credential();
    stored.username_value = u("Adam");
    stored.password_value = pw("Adam_password");
    let mut parsed = test_credential();
    parsed.username_value.clear();
    assert!(get_match_for_updating(&parsed, &[&stored], true).is_none());
}

#[test]
fn make_normalized_blocklisted_form_android() {
    let blocklisted = with_env(|env| {
        make_normalized_blocklisted_form(
            Digest::from_password_form(&test_android_credential()),
            env,
        )
    });
    assert!(blocklisted.blocked_by_user);
    assert_eq!(blocklisted.scheme, Scheme::Html);
    assert_eq!(blocklisted.signon_realm, TEST_ANDROID_REALM);
    assert_eq!(blocklisted.url, gurl(TEST_ANDROID_REALM));
}

#[test]
fn make_normalized_blocklisted_form_html() {
    let blocklisted = with_env(|env| {
        make_normalized_blocklisted_form(Digest::from_password_form(&test_credential()), env)
    });
    assert!(blocklisted.blocked_by_user);
    assert_eq!(blocklisted.scheme, Scheme::Html);
    assert_eq!(blocklisted.signon_realm, "https://example.com/");
    assert_eq!(blocklisted.url, gurl("https://example.com/"));
}

#[test]
fn make_normalized_blocklisted_form_proxy() {
    let blocklisted = with_env(|env| {
        make_normalized_blocklisted_form(Digest::from_password_form(&test_proxy_credential()), env)
    });
    assert!(blocklisted.blocked_by_user);
    assert_eq!(blocklisted.scheme, Scheme::Basic);
    assert_eq!(blocklisted.signon_realm, TEST_PROXY_SIGNON_REALM);
    assert_eq!(blocklisted.url, gurl(TEST_PROXY_ORIGIN));
}

#[test]
fn strip_auth_and_params_removes_credentials_query_and_ref() {
    let url = gurl("https://login:password@example.com/login/?param=value#ref");
    assert_eq!(
        strip_auth_and_params(&url),
        gurl("https://example.com/login/")
    );
}

#[test]
fn construct_gurl_with_scheme_cases() {
    let test_cases = [
        ("example.com", "https://example.com"),
        ("127.0.0.1", "http://127.0.0.1"),
        ("file:///Test/example.html", "file:///Test/example.html"),
        ("https://www.example.com", "https://www.example.com"),
        ("example", "https://example"),
    ];
    for (input, expected) in test_cases {
        assert_eq!(construct_gurl_with_scheme(input), gurl(expected), "{input}");
    }
}

#[test]
fn get_signon_realm_cases() {
    let test_cases = [
        ("http://example.com/", "http://example.com/"),
        ("http://example.com/signup", "http://example.com/"),
        ("https://google.com/auth?a=1#b", "https://google.com/"),
        (
            "https://username:password@google.com/",
            "https://google.com/",
        ),
    ];
    for (url, expected) in test_cases {
        assert_eq!(get_signon_realm(&gurl(url)), expected, "{url}");
    }
}
