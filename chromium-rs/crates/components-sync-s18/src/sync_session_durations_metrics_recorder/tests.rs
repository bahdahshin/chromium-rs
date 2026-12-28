// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `SyncSessionDurationsMetricsRecorder`, ported from
//! `components/sync/service/sync_session_durations_metrics_recorder_unittest.cc`.
//!
//! Each C++ `TEST_P` runs as two tests, `_feature_off` and `_feature_on`, which
//! set `kSyncSessionDurationsWaitForRefreshTokens` to false and to true. The
//! fixtures and the fake sync service and identity manager are in `fakes`.

mod fakes;

use std::collections::BTreeMap;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta};
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s5::account_info::CoreAccountInfo;
use components_sync_s6::service::sync_service::SyncService;
use google_apis_gaia_s1::gaia_id::GaiaId;

use super::SigninStatus;
use fakes::{Env, ACCOUNT_EMAIL, ACCOUNT_GAIA_ID};

/// `kSessionTime`.
const SESSION_TIME: TimeDelta = TimeDelta::from_millis(10_000);

/// The suffixes of the session histograms, in the order of the C++ tests.
const SIGNIN_UNKNOWN_DURATION: &str = "Signin.SessionWithCookieSigninStatusUnknown.Duration";

/// The suffixes of the histograms that are logged by the sync and account state
/// of the session.
const SYNC_AND_ACCOUNT_SUFFIXES: [&str; 5] = [
    "NotOptedInToSyncWithAccount",
    "NotOptedInToSyncWithAccountInAuthError",
    "NotOptedInToSyncWithoutAccount",
    "OptedInToSyncWithoutAccount",
    "OptedInToSyncWithAccount",
];

/// Every suffix that the tests check.
const ALL_SUFFIXES: [&str; 7] = [
    "WithAccount",
    "WithoutAccount",
    "NotOptedInToSyncWithAccount",
    "NotOptedInToSyncWithAccountInAuthError",
    "NotOptedInToSyncWithoutAccount",
    "OptedInToSyncWithAccount",
    "OptedInToSyncWithoutAccount",
];

/// `GetSessionHistogramName`.
fn max_1_day_name(suffix: &str) -> String {
    format!("Session.TotalDurationMax1Day.{suffix}")
}

/// `GetSessionHistogramLegacyName`.
fn legacy_name(suffix: &str) -> String {
    format!("Session.TotalDuration.{suffix}")
}

/// `base::HistogramTester`: the counts are those recorded since the tester was
/// made. The names are the ones that the tests check.
struct HistogramTester<'a> {
    histograms: &'a Histograms,
    baseline: BTreeMap<String, usize>,
}

impl<'a> HistogramTester<'a> {
    fn new(histograms: &'a Histograms) -> Self {
        let mut names = vec![SIGNIN_UNKNOWN_DURATION.to_string()];
        for suffix in ALL_SUFFIXES {
            names.push(max_1_day_name(suffix));
            names.push(max_1_day_name(&format!("{suffix}.Profile1")));
            names.push(legacy_name(suffix));
        }
        let baseline = names
            .into_iter()
            .map(|name| {
                let count = histograms.samples(&name).len();
                (name, count)
            })
            .collect();
        HistogramTester {
            histograms,
            baseline,
        }
    }

    /// The samples recorded to `name` since the tester was made.
    fn new_samples(&self, name: &str) -> Vec<i64> {
        let all = self.histograms.samples(name);
        let start = self.baseline.get(name).copied().unwrap_or(0);
        all.get(start..).unwrap_or(&[]).to_vec()
    }

    /// `ExpectTimeBucketCount`. The recorder records durations in milliseconds
    /// and the tests use values that fall in one bucket each.
    fn expect_time_bucket_count(&self, name: &str, duration: TimeDelta, expected: usize) {
        let millis = duration.in_millis();
        let actual = self
            .new_samples(name)
            .iter()
            .filter(|&&sample| sample == millis)
            .count();
        assert_eq!(actual, expected, "bucket of {duration:?} in {name}");
    }

    /// `ExpectTotalCount`.
    fn expect_total_count(&self, name: &str, expected: usize) {
        assert_eq!(self.new_samples(name).len(), expected, "total of {name}");
    }
}

/// `ExpectOneSessionWithDuration`.
fn expect_one_session_with_duration(
    ht: &HistogramTester<'_>,
    suffixes: &[&str],
    expected_session_time: TimeDelta,
) {
    for suffix in suffixes {
        ht.expect_time_bucket_count(&max_1_day_name(suffix), expected_session_time, 1);
        ht.expect_time_bucket_count(
            &max_1_day_name(&format!("{suffix}.Profile1")),
            expected_session_time,
            1,
        );
        ht.expect_time_bucket_count(&legacy_name(suffix), expected_session_time, 1);
    }
}

/// `ExpectOneSession`.
fn expect_one_session(ht: &HistogramTester<'_>, suffixes: &[&str]) {
    for suffix in suffixes {
        ht.expect_total_count(&max_1_day_name(suffix), 1);
        ht.expect_total_count(&max_1_day_name(&format!("{suffix}.Profile1")), 1);
        ht.expect_total_count(&legacy_name(suffix), 1);
    }
}

/// `ExpectNoSession`.
fn expect_no_session(ht: &HistogramTester<'_>, suffixes: &[&str]) {
    for suffix in suffixes {
        ht.expect_total_count(&max_1_day_name(suffix), 0);
        ht.expect_total_count(&max_1_day_name(&format!("{suffix}.Profile1")), 0);
        ht.expect_total_count(&legacy_name(suffix), 0);
    }
}

/// `ExpectNoSyncAndAccountSession`.
fn expect_no_sync_and_account_session(ht: &HistogramTester<'_>) {
    expect_no_session(ht, &SYNC_AND_ACCOUNT_SUFFIXES);
}

/// `ExpectOnlySyncAndAccountSessionWithDuration`: only `expected_suffix` has a
/// session, and it has the duration.
fn expect_only_sync_and_account_session_with_duration(
    ht: &HistogramTester<'_>,
    expected_suffix: &str,
    expected_duration: TimeDelta,
) {
    for suffix in SYNC_AND_ACCOUNT_SUFFIXES {
        if suffix == expected_suffix {
            expect_one_session_with_duration(ht, &[suffix], expected_duration);
        } else {
            expect_no_session(ht, &[suffix]);
        }
    }
}

/// `SignedIn` cookie accounts of the tests: `foo@gmail.com`.
fn foo_cookie_accounts() -> Vec<(String, GaiaId)> {
    vec![(
        ACCOUNT_EMAIL.to_string(),
        GaiaId::new(ACCOUNT_GAIA_ID.to_string()),
    )]
}

/// `StartAndEndSession`: a new recorder that starts and ends one session.
fn start_and_end_session(env: &Env, session_time: TimeDelta) {
    let recorder = env.recorder();
    recorder.on_session_started(env.clock.now_ticks());
    recorder.on_session_ended(session_time);
}

/// `SignInWithUnloadedRefreshTokens`. The recorder does not exist yet, so the
/// events are not delivered to it.
fn sign_in_with_unloaded_refresh_tokens(env: &Env, consent: ConsentLevel) -> CoreAccountInfo {
    // Drain the initial token load, so that it cannot complete mid-test.
    env.wait_for_refresh_tokens_loaded(None);
    let account = env.set_primary_account(None, consent);
    env.sync_service
        .set_signed_in_with_account(consent, account.clone());
    env.reset_to_accounts_not_yet_loaded_from_disk_state();
    assert!(!env.identity.has_token(&account.account_id));
    assert!(!env.identity.tokens_loaded());
    account
}

#[test]
fn web_signed_out() {
    let env = Env::new(false);
    env.set_cookie_accounts(None, &[]);

    let ht = HistogramTester::new(&env.histograms);
    start_and_end_session(&env, SESSION_TIME);

    expect_one_session_with_duration(&ht, &["WithoutAccount"], SESSION_TIME);
    expect_no_session(&ht, &["WithAccount"]);
    ht.expect_time_bucket_count(SIGNIN_UNKNOWN_DURATION, SESSION_TIME, 0);
}

#[test]
fn web_signed_in() {
    let env = Env::new(false);
    env.set_cookie_accounts(None, &foo_cookie_accounts());

    let ht = HistogramTester::new(&env.histograms);
    start_and_end_session(&env, SESSION_TIME);

    expect_one_session_with_duration(&ht, &["WithAccount"], SESSION_TIME);
    expect_no_session(&ht, &["WithoutAccount"]);
    ht.expect_total_count(SIGNIN_UNKNOWN_DURATION, 0);
}

#[test]
fn web_signed_in_stale_cookie() {
    let env = Env::new(false);
    env.set_cookie_accounts(None, &foo_cookie_accounts());
    env.set_freshness_of_accounts_in_gaia_cookie(false);

    let ht = HistogramTester::new(&env.histograms);
    start_and_end_session(&env, SESSION_TIME);

    expect_one_session_with_duration(&ht, &["WithAccount"], SESSION_TIME);
    expect_no_session(&ht, &["WithoutAccount"]);
    ht.expect_time_bucket_count(SIGNIN_UNKNOWN_DURATION, SESSION_TIME, 1);
}

#[test]
fn not_opted_in_to_sync_signed_out() {
    let env = Env::new(false);

    let ht = HistogramTester::new(&env.histograms);
    start_and_end_session(&env, SESSION_TIME);

    expect_one_session_with_duration(&ht, &["NotOptedInToSyncWithoutAccount"], SESSION_TIME);
    expect_no_session(
        &ht,
        &[
            "NotOptedInToSyncWithAccount",
            "NotOptedInToSyncWithAccountInAuthError",
            "OptedInToSyncWithoutAccount",
            "OptedInToSyncWithAccount",
        ],
    );
}

#[test]
fn not_opted_in_to_sync_signed_in() {
    let env = Env::new(false);
    env.sign_in(None, ConsentLevel::Signin);

    let ht = HistogramTester::new(&env.histograms);
    start_and_end_session(&env, SESSION_TIME);

    expect_one_session_with_duration(&ht, &["NotOptedInToSyncWithAccount"], SESSION_TIME);
    expect_no_session(
        &ht,
        &[
            "NotOptedInToSyncWithAccountInAuthError",
            "NotOptedInToSyncWithoutAccount",
            "OptedInToSyncWithoutAccount",
            "OptedInToSyncWithAccount",
        ],
    );
}

#[test]
fn sync_disabled_primary_account_in_auth_error() {
    let env = Env::new(false);
    env.sign_in(None, ConsentLevel::Signin);
    env.set_invalid_credentials_auth_error(None);

    let ht = HistogramTester::new(&env.histograms);
    start_and_end_session(&env, SESSION_TIME);

    expect_one_session_with_duration(
        &ht,
        &["NotOptedInToSyncWithAccountInAuthError"],
        SESSION_TIME,
    );
    expect_no_session(
        &ht,
        &[
            "NotOptedInToSyncWithAccount",
            "NotOptedInToSyncWithoutAccount",
            "OptedInToSyncWithoutAccount",
            "OptedInToSyncWithAccount",
        ],
    );
}

#[test]
fn opted_in_to_sync_sync_active() {
    let env = Env::new(false);
    env.sign_in(None, ConsentLevel::Sync);

    let ht = HistogramTester::new(&env.histograms);
    start_and_end_session(&env, SESSION_TIME);

    expect_one_session_with_duration(&ht, &["OptedInToSyncWithAccount"], SESSION_TIME);
    expect_no_session(
        &ht,
        &[
            "NotOptedInToSyncWithoutAccount",
            "NotOptedInToSyncWithoutAccount",
            "NotOptedInToSyncWithAccountInAuthError",
            "OptedInToSyncWithoutAccount",
        ],
    );
}

#[test]
fn opted_in_to_sync_sync_disabled_by_enterprise_policy() {
    let env = Env::new(false);
    env.sign_in(None, ConsentLevel::Sync);
    env.sync_service.set_allowed_by_enterprise_policy(false);

    let ht = HistogramTester::new(&env.histograms);
    start_and_end_session(&env, SESSION_TIME);

    // If the user opted in to sync, but then disabled sync via enterprise
    // policy, then they are counted as having opted out of sync.
    expect_one_session_with_duration(&ht, &["NotOptedInToSyncWithAccount"], SESSION_TIME);
    expect_no_session(
        &ht,
        &[
            "NotOptedInToSyncWithoutAccount",
            "NotOptedInToSyncWithAccountInAuthError",
            "OptedInToSyncWithoutAccount",
            "OptedInToSyncWithAccount",
        ],
    );
}

#[test]
fn opted_in_to_sync_primary_account_in_auth_error() {
    let env = Env::new(false);
    env.sign_in(None, ConsentLevel::Sync);
    env.set_invalid_credentials_auth_error(None);

    let ht = HistogramTester::new(&env.histograms);
    start_and_end_session(&env, SESSION_TIME);

    expect_one_session_with_duration(&ht, &["OptedInToSyncWithoutAccount"], SESSION_TIME);
    expect_no_session(
        &ht,
        &[
            "NotOptedInToSyncWithoutAccount",
            "NotOptedInToSyncWithoutAccount",
            "NotOptedInToSyncWithAccountInAuthError",
            "OptedInToSyncWithAccount",
        ],
    );
}

#[test]
fn not_opted_in_to_sync_secondary_account_in_auth_error() {
    let env = Env::new(false);
    let account = env.make_account_available(None);
    env.update_persistent_error_for_account(None, &account);

    let ht = HistogramTester::new(&env.histograms);
    start_and_end_session(&env, SESSION_TIME);

    // The account is in auth error, so they are counted as not having any
    // browser account.
    expect_one_session_with_duration(&ht, &["NotOptedInToSyncWithoutAccount"], SESSION_TIME);
    expect_no_session(
        &ht,
        &[
            "NotOptedInToSyncWithAccount",
            "NotOptedInToSyncWithAccountInAuthError",
            "OptedInToSyncWithoutAccount",
            "OptedInToSyncWithAccount",
        ],
    );
}

#[test]
fn sync_unknown_on_startup() {
    let env = Env::new(false);
    env.sign_in(None, ConsentLevel::Sync);

    // Simulate sync initializing (before first connection to the server).
    env.sync_service.set_empty_last_cycle_snapshot();
    assert!(env.sync_service.is_sync_feature_active());
    assert!(!env.sync_service.has_completed_sync_cycle());

    let ht = HistogramTester::new(&env.histograms);
    start_and_end_session(&env, SESSION_TIME);

    expect_one_session_with_duration(&ht, &["NotOptedInToSyncWithAccount"], SESSION_TIME);
    expect_no_session(
        &ht,
        &[
            "NotOptedInToSyncWithoutAccount",
            "NotOptedInToSyncWithAccountInAuthError",
            "OptedInToSyncWithoutAccount",
            "OptedInToSyncWithoutAccount",
        ],
    );
}

#[test]
fn sync_unknown_on_startup_then_starts() {
    let env = Env::new(false);
    env.sign_in(None, ConsentLevel::Sync);

    // Simulate sync initializing (before first connection to the server).
    let active_sync_snapshot = env.sync_service.get_last_cycle_snapshot_for_debugging();
    env.sync_service.set_empty_last_cycle_snapshot();
    assert!(env.sync_service.is_sync_feature_active());
    assert!(!env.sync_service.has_completed_sync_cycle());

    let recorder = env.recorder();
    {
        let ht = HistogramTester::new(&env.histograms);
        recorder.on_session_started(env.clock.now_ticks());

        // Activate sync.
        env.sync_service
            .set_last_cycle_snapshot(active_sync_snapshot);
        assert!(env.sync_service.is_sync_feature_active());
        assert!(env.sync_service.has_completed_sync_cycle());
        recorder.on_state_changed();
        // Sync was in unknown state, so histograms should not be logged.
        expect_no_session(
            &ht,
            &[
                "NotOptedInToSyncWithAccount",
                "NotOptedInToSyncWithoutAccount",
                "NotOptedInToSyncWithAccountInAuthError",
                "OptedInToSyncWithoutAccount",
                "OptedInToSyncWithoutAccount",
            ],
        );
    }

    {
        let ht = HistogramTester::new(&env.histograms);
        recorder.on_session_ended(SESSION_TIME);
        expect_one_session(&ht, &["OptedInToSyncWithAccount"]);
        expect_no_session(
            &ht,
            &[
                "NotOptedInToSyncWithAccount",
                "NotOptedInToSyncWithoutAccount",
                "NotOptedInToSyncWithAccountInAuthError",
                "OptedInToSyncWithoutAccount",
            ],
        );
    }
}

#[test]
fn enable_sync() {
    let env = Env::new(false);
    let recorder = env.recorder();

    {
        let ht = HistogramTester::new(&env.histograms);
        recorder.on_session_started(env.clock.now_ticks());
        env.sign_in(Some(&recorder), ConsentLevel::Sync);

        // The initial state of the record was signed out, with sync off. Signing
        // in at ConsentLevel::kSync, without a refresh token, logs the previous
        // state. Adding the refresh token logs the auth error state. Turning
        // sync on logs the opted-in state.
        expect_one_session(&ht, &["NotOptedInToSyncWithoutAccount"]);
        expect_one_session(&ht, &["NotOptedInToSyncWithAccountInAuthError"]);
        expect_one_session(&ht, &["NotOptedInToSyncWithAccount"]);
        expect_no_session(
            &ht,
            &["OptedInToSyncWithoutAccount", "OptedInToSyncWithAccount"],
        );
    }

    {
        let ht = HistogramTester::new(&env.histograms);
        recorder.on_session_ended(SESSION_TIME);
        // When the session ends, the last state is logged.
        expect_one_session(&ht, &["OptedInToSyncWithAccount"]);
        expect_no_session(
            &ht,
            &[
                "NotOptedInToSyncWithoutAccount",
                "NotOptedInToSyncWithAccount",
                "NotOptedInToSyncWithAccountInAuthError",
                "OptedInToSyncWithoutAccount",
            ],
        );
    }
}

#[test]
fn enter_auth_error() {
    let env = Env::new(false);
    env.sign_in(None, ConsentLevel::Sync);
    let recorder = env.recorder();

    {
        let ht = HistogramTester::new(&env.histograms);
        recorder.on_session_started(env.clock.now_ticks());
        env.set_invalid_credentials_auth_error(Some(&recorder));
        expect_one_session(&ht, &["OptedInToSyncWithAccount"]);
        expect_no_session(
            &ht,
            &[
                "NotOptedInToSyncWithAccount",
                "NotOptedInToSyncWithoutAccount",
                "NotOptedInToSyncWithAccountInAuthError",
                "OptedInToSyncWithoutAccount",
            ],
        );
    }
    {
        let ht = HistogramTester::new(&env.histograms);
        recorder.on_session_ended(SESSION_TIME);
        expect_one_session(&ht, &["OptedInToSyncWithoutAccount"]);
        expect_no_session(
            &ht,
            &[
                "NotOptedInToSyncWithAccount",
                "NotOptedInToSyncWithoutAccount",
                "NotOptedInToSyncWithAccountInAuthError",
                "OptedInToSyncWithAccount",
            ],
        );
    }
}

#[test]
fn fixed_auth_error() {
    let env = Env::new(false);
    env.sign_in(None, ConsentLevel::Sync);
    env.set_invalid_credentials_auth_error(None);
    let recorder = env.recorder();

    {
        let ht = HistogramTester::new(&env.histograms);
        recorder.on_session_started(env.clock.now_ticks());
        env.clear_auth_error(Some(&recorder));
        expect_one_session(&ht, &["OptedInToSyncWithoutAccount"]);
        expect_no_session(
            &ht,
            &[
                "NotOptedInToSyncWithAccount",
                "NotOptedInToSyncWithoutAccount",
                "NotOptedInToSyncWithAccountInAuthError",
                "OptedInToSyncWithAccount",
            ],
        );
    }
    {
        let ht = HistogramTester::new(&env.histograms);
        recorder.on_session_ended(SESSION_TIME);
        expect_one_session(&ht, &["OptedInToSyncWithAccount"]);
        expect_no_session(
            &ht,
            &[
                "NotOptedInToSyncWithAccount",
                "NotOptedInToSyncWithoutAccount",
                "NotOptedInToSyncWithAccountInAuthError",
                "OptedInToSyncWithoutAccount",
            ],
        );
    }
}

fn signed_out_before_refresh_tokens_loaded(wait_for_refresh_tokens: bool) {
    let env = Env::new(wait_for_refresh_tokens);
    env.wait_for_refresh_tokens_loaded(None);
    env.reset_to_accounts_not_yet_loaded_from_disk_state();

    let recorder = env.recorder();
    assert_eq!(recorder.get_signin_status(), SigninStatus::SignedOut);

    let ht = HistogramTester::new(&env.histograms);
    recorder.on_session_started(env.clock.now_ticks());
    env.fast_forward_by(TimeDelta::from_millis(8_000));
    env.reload_accounts_from_disk();
    env.wait_for_refresh_tokens_loaded(Some(&recorder));
    expect_no_sync_and_account_session(&ht);

    env.fast_forward_by(TimeDelta::from_millis(2_000));
    recorder.on_session_ended(SESSION_TIME);
    expect_only_sync_and_account_session_with_duration(
        &ht,
        "NotOptedInToSyncWithoutAccount",
        SESSION_TIME,
    );
}

#[test]
fn signed_out_before_refresh_tokens_loaded_feature_off() {
    signed_out_before_refresh_tokens_loaded(false);
}

#[test]
fn signed_out_before_refresh_tokens_loaded_feature_on() {
    signed_out_before_refresh_tokens_loaded(true);
}

fn signed_in_before_tokens_load_session_ends_before_tokens_load(wait_for_refresh_tokens: bool) {
    let env = Env::new(wait_for_refresh_tokens);
    sign_in_with_unloaded_refresh_tokens(&env, ConsentLevel::Signin);

    let recorder = env.recorder();
    let expected_status = if wait_for_refresh_tokens {
        SigninStatus::SignedIn
    } else {
        SigninStatus::SignedInWithError
    };
    assert_eq!(recorder.get_signin_status(), expected_status);
    assert!(!recorder.is_syncing());

    let ht = HistogramTester::new(&env.histograms);
    recorder.on_session_started(env.clock.now_ticks());
    env.fast_forward_by(SESSION_TIME);
    recorder.on_session_ended(SESSION_TIME);
    let expected_suffix = if wait_for_refresh_tokens {
        "NotOptedInToSyncWithAccount"
    } else {
        "NotOptedInToSyncWithAccountInAuthError"
    };
    expect_only_sync_and_account_session_with_duration(&ht, expected_suffix, SESSION_TIME);
}

#[test]
fn signed_in_before_refresh_tokens_loaded_session_ends_before_tokens_load_feature_off() {
    signed_in_before_tokens_load_session_ends_before_tokens_load(false);
}

#[test]
fn signed_in_before_refresh_tokens_loaded_session_ends_before_tokens_load_feature_on() {
    signed_in_before_tokens_load_session_ends_before_tokens_load(true);
}

fn signed_in_before_refresh_tokens_loaded_no_token_loaded(wait_for_refresh_tokens: bool) {
    let env = Env::new(wait_for_refresh_tokens);
    sign_in_with_unloaded_refresh_tokens(&env, ConsentLevel::Signin);

    let recorder = env.recorder();

    let ht = HistogramTester::new(&env.histograms);
    recorder.on_session_started(env.clock.now_ticks());
    env.fast_forward_by(TimeDelta::from_millis(8_000));

    env.reload_accounts_from_disk();
    env.wait_for_refresh_tokens_loaded(Some(&recorder));
    assert_eq!(
        recorder.get_signin_status(),
        SigninStatus::SignedInWithError
    );
    expect_no_sync_and_account_session(&ht);

    env.fast_forward_by(TimeDelta::from_millis(2_000));
    recorder.on_session_ended(SESSION_TIME);
    expect_only_sync_and_account_session_with_duration(
        &ht,
        "NotOptedInToSyncWithAccountInAuthError",
        SESSION_TIME,
    );
}

#[test]
fn signed_in_before_refresh_tokens_loaded_no_token_loaded_feature_off() {
    signed_in_before_refresh_tokens_loaded_no_token_loaded(false);
}

#[test]
fn signed_in_before_refresh_tokens_loaded_no_token_loaded_feature_on() {
    signed_in_before_refresh_tokens_loaded_no_token_loaded(true);
}

fn signed_in_before_refresh_tokens_loaded_valid_token_loaded(wait_for_refresh_tokens: bool) {
    let env = Env::new(wait_for_refresh_tokens);
    let account = sign_in_with_unloaded_refresh_tokens(&env, ConsentLevel::Signin);

    let recorder = env.recorder();

    let ht_load = HistogramTester::new(&env.histograms);
    recorder.on_session_started(env.clock.now_ticks());
    env.fast_forward_by(TimeDelta::from_millis(8_000));

    env.load_primary_refresh_token_from_disk(Some(&recorder), &account);
    assert_eq!(recorder.get_signin_status(), SigninStatus::SignedIn);
    if wait_for_refresh_tokens {
        expect_no_sync_and_account_session(&ht_load);
    } else {
        expect_only_sync_and_account_session_with_duration(
            &ht_load,
            "NotOptedInToSyncWithAccountInAuthError",
            TimeDelta::from_millis(8_000),
        );
    }

    let ht_end = HistogramTester::new(&env.histograms);
    env.fast_forward_by(TimeDelta::from_millis(2_000));
    recorder.on_session_ended(SESSION_TIME);
    expect_only_sync_and_account_session_with_duration(
        &ht_end,
        "NotOptedInToSyncWithAccount",
        if wait_for_refresh_tokens {
            SESSION_TIME
        } else {
            TimeDelta::from_millis(2_000)
        },
    );
}

#[test]
fn signed_in_before_refresh_tokens_loaded_valid_token_loaded_feature_off() {
    signed_in_before_refresh_tokens_loaded_valid_token_loaded(false);
}

#[test]
fn signed_in_before_refresh_tokens_loaded_valid_token_loaded_feature_on() {
    signed_in_before_refresh_tokens_loaded_valid_token_loaded(true);
}

// The C++ test notes that it is to be removed once `kSync` is gone.
fn signed_in_with_sync_before_refresh_tokens_loaded(wait_for_refresh_tokens: bool) {
    let env = Env::new(wait_for_refresh_tokens);
    let account = sign_in_with_unloaded_refresh_tokens(&env, ConsentLevel::Sync);
    env.sync_service.set_empty_last_cycle_snapshot();

    let recorder = env.recorder();
    assert!(!recorder.is_syncing());

    let ht = HistogramTester::new(&env.histograms);
    recorder.on_session_started(env.clock.now_ticks());
    env.fast_forward_by(TimeDelta::from_millis(4_000));

    // Refresh tokens finish loading while Sync is still initializing.
    env.load_primary_refresh_token_from_disk(Some(&recorder), &account);
    assert!(!recorder.is_syncing());
    expect_no_sync_and_account_session(&ht);

    // Sync completes its first cycle and becomes active.
    env.fast_forward_by(TimeDelta::from_millis(3_000));
    env.sync_service.set_non_empty_last_cycle_snapshot();
    recorder.on_state_changed();
    assert!(recorder.is_syncing());
    expect_no_sync_and_account_session(&ht);

    env.fast_forward_by(TimeDelta::from_millis(3_000));
    recorder.on_session_ended(SESSION_TIME);
    expect_only_sync_and_account_session_with_duration(
        &ht,
        "OptedInToSyncWithAccount",
        SESSION_TIME,
    );
}

#[test]
fn signed_in_with_sync_before_refresh_tokens_loaded_feature_off() {
    signed_in_with_sync_before_refresh_tokens_loaded(false);
}

#[test]
fn signed_in_with_sync_before_refresh_tokens_loaded_feature_on() {
    signed_in_with_sync_before_refresh_tokens_loaded(true);
}
