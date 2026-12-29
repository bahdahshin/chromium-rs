// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/is_potentially_trustworthy_unittest.cc`: the two `TEST_F`
//! cases of `NetSecureOriginAllowlistTest`.
//!
//! The C++ allowlist is process-wide, and gtest runs its tests one after the
//! other. The tests here take a lock, so that they do not run at the same time
//! on this process. `TearDown` is the drop of the guard.

use crate::is_potentially_trustworthy::*;
use chromium_base::command_line::CommandLine;
use net_base_s1::registry_controlled_domain::{RuleList, SuffixSet};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use third_party_api::icu::Idna;
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

const UNSAFELY_TREAT_INSECURE_ORIGIN_AS_SECURE: &str = "unsafely-treat-insecure-origin-as-secure";

/// The IDNA of the default `url_parse_s1::Url`: none.
struct NoIdna;

impl Idna for NoIdna {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

static NO_IDNA: NoIdna = NoIdna;

/// The public suffix list of the tests: none. The URLs of these tests have
/// no wildcard, so the registry is not looked up.
fn no_suffixes() -> &'static RuleList {
    static RULES: OnceLock<RuleList> = OnceLock::new();
    RULES.get_or_init(|| RuleList::new(&[], &[]))
}

impl TrustworthyDeps for Url<'_> {
    fn idna(&self) -> &dyn Idna {
        &NO_IDNA
    }

    fn suffix_set(&self) -> &dyn SuffixSet {
        no_suffixes()
    }
}

static TEST_LOCK: Mutex<()> = Mutex::new(());

/// Holds the test lock. Dropping it is `TearDown`: it empties the allowlist,
/// and gives the process an empty command line again.
struct TestGuard {
    _lock: MutexGuard<'static, ()>,
}

impl Drop for TestGuard {
    fn drop(&mut self) {
        SecureOriginAllowlist::get_instance().reset_for_testing();
        set_process_command_line(CommandLine::from_argv(std::iter::empty::<&str>()));
    }
}

fn setup() -> TestGuard {
    TestGuard {
        _lock: TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner),
    }
}

fn gurl(text: &str) -> GURL {
    url_parse_s1::gurl(text)
}

fn origin_of(text: &str) -> Origin {
    Origin::create(&Url::default(), &gurl(text))
}

fn test_is_origin_allowlisted(text: &str) -> bool {
    SecureOriginAllowlist::get_instance().is_origin_allowlisted(&Url::default(), &origin_of(text))
}

fn test_is_url_potentially_trustworthy(text: &str) -> bool {
    is_url_potentially_trustworthy(&Url::default(), &gurl(text))
}

fn test_is_origin_potentially_trustworthy(text: &str) -> bool {
    is_origin_potentially_trustworthy(&Url::default(), &origin_of(text))
}

#[test]
fn basic_trustworthiness() {
    let _guard = setup();
    assert!(test_is_url_potentially_trustworthy("https://example.com/"));
    assert!(test_is_origin_potentially_trustworthy(
        "https://example.com/"
    ));
    assert!(test_is_url_potentially_trustworthy("wss://example.com/"));
    assert!(test_is_url_potentially_trustworthy("http://localhost/"));
    assert!(test_is_origin_potentially_trustworthy("http://localhost/"));
    assert!(test_is_url_potentially_trustworthy(
        "http://localhost:8000/report"
    ));
    assert!(test_is_url_potentially_trustworthy("http://127.0.0.1/"));
    assert!(test_is_origin_potentially_trustworthy("http://127.0.0.1/"));
    assert!(test_is_url_potentially_trustworthy(
        "http://127.0.0.1:8000/report"
    ));
    assert!(test_is_url_potentially_trustworthy("http://[::1]/"));
    assert!(test_is_origin_potentially_trustworthy("http://[::1]/"));
    assert!(!test_is_url_potentially_trustworthy("http://example.com/"));
    assert!(!test_is_origin_potentially_trustworthy(
        "http://example.com/"
    ));
    assert!(!test_is_url_potentially_trustworthy(
        "http://insecure.test/"
    ));
}

#[test]
fn unsafely_treat_insecure_origin_as_secure() {
    let _guard = setup();
    assert!(!test_is_origin_allowlisted("http://example.com/a.html"));
    assert!(!test_is_url_potentially_trustworthy(
        "http://example.com/a.html"
    ));

    let mut command_line = CommandLine::from_argv(std::iter::empty::<&str>());
    command_line.append_switch(
        UNSAFELY_TREAT_INSECURE_ORIGIN_AS_SECURE,
        "http://example.com,http://127.example.com",
    );
    set_process_command_line(command_line);
    SecureOriginAllowlist::get_instance().reset_for_testing();

    assert!(test_is_origin_allowlisted("http://example.com/a.html"));
    assert!(test_is_origin_allowlisted("http://127.example.com/a.html"));
    assert!(test_is_url_potentially_trustworthy(
        "http://example.com/a.html"
    ));
    assert!(test_is_url_potentially_trustworthy(
        "http://127.example.com/a.html"
    ));
}
