// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use url_parse_s1::gurl;

use super::*;
use crate::safety_tip_test_utils::{
    get_or_create_safety_tips_config, initialize_blank_lookalike_allowlist_for_testing,
    initialize_safety_tip_config, set_safety_tip_allowlist_patterns, TestRegex,
};
use crate::safety_tips_proto::{Cohort, FlagType, FlaggedPage, HostPattern, UrlPattern};

fn is_target_allowlisted(hostname: &str) -> bool {
    is_target_host_allowlisted_by_safety_tips_component::<TestRegex>(
        get_safety_tips_remote_config_proto().as_deref(),
        hostname,
    )
}

fn is_url_allowlisted(url: &str) -> bool {
    let proto = get_safety_tips_remote_config_proto().expect("a config is installed");
    is_url_allowlisted_by_safety_tips_component(&proto, &gurl(url), &gurl(url))
}

/// `ConfigureAllowlistWithScopes`.
fn configure_allowlist_with_scopes() {
    let mut config_proto = get_or_create_safety_tips_config();
    config_proto.allowed_pattern.clear();
    config_proto.canonical_pattern.clear();
    config_proto.cohort.clear();

    // Note that allowed_pattern *must* stay sorted.

    // error-canonical-index.tld has a cohort with an invalid allowed index.
    config_proto.allowed_pattern.push(UrlPattern {
        pattern: Some("error-allowed-index.tld/".to_owned()),
        cohort_index: vec![0],
    });
    config_proto.cohort.push(Cohort {
        allowed_index: vec![100],
        canonical_index: vec![],
    });

    // error-canonical-index.tld has a cohort with an invalid canonical index.
    config_proto.allowed_pattern.push(UrlPattern {
        pattern: Some("error-canonical-index.tld/".to_owned()),
        cohort_index: vec![1],
    });
    config_proto.cohort.push(Cohort {
        allowed_index: vec![],
        canonical_index: vec![100],
    });

    // error-cohort-index.tld has an invalid index.
    config_proto.allowed_pattern.push(UrlPattern {
        pattern: Some("error-cohort-index.tld/".to_owned()),
        cohort_index: vec![100],
    });

    // siteA.tld is only a canonical_pattern, so can't spoof anyone.
    config_proto.canonical_pattern.push(UrlPattern {
        pattern: Some("sitea.tld/".to_owned()),
        cohort_index: vec![],
    });

    // siteB.tld is only allowed to spoof siteA.tld and itself.
    config_proto.allowed_pattern.push(UrlPattern {
        pattern: Some("siteb.tld/".to_owned()),
        cohort_index: vec![2],
    });
    config_proto.cohort.push(Cohort {
        allowed_index: vec![3],   // siteB
        canonical_index: vec![0], // siteA
    });

    // siteC.tld is allowed to spoof siteB.tld and itself.
    config_proto.allowed_pattern.push(UrlPattern {
        pattern: Some("sitec.tld/".to_owned()),
        cohort_index: vec![3],
    });
    config_proto.cohort.push(Cohort {
        allowed_index: vec![3, 4], // siteB, siteC
        canonical_index: vec![],
    });

    // siteD.tld is allowed to spoof anyone, so has no cohort.
    config_proto.allowed_pattern.push(UrlPattern {
        pattern: Some("sited.tld/".to_owned()),
        cohort_index: vec![],
    });

    // Implicitly, siteE.tld can't spoof anyone, since it isn't in the proto.

    set_safety_tips_remote_config_proto(Some(config_proto));
}

#[test]
fn test_basic_url_allowlist() {
    set_safety_tip_allowlist_patterns(vec!["example.com/".to_owned()], vec![], vec![]);
    let config = get_safety_tips_remote_config_proto().expect("a config is installed");

    // Basic unscoped entries are allowed to spoof any ("canonical") domain.
    assert!(is_url_allowlisted_by_safety_tips_component(
        &config,
        &gurl("http://example.com"),
        &gurl("http://example.com"),
    ));
    assert!(is_url_allowlisted_by_safety_tips_component(
        &config,
        &gurl("http://example.com"),
        &gurl("http://example.org"),
    ));

    assert!(!is_url_allowlisted_by_safety_tips_component(
        &config,
        &gurl("http://example.org"),
        &gurl("http://example.org"),
    ));
}

#[test]
fn test_scoped_url_allowlist() {
    configure_allowlist_with_scopes();
    let config = get_safety_tips_remote_config_proto().expect("a config is installed");
    let check = |visited: &str, canonical: &str| {
        is_url_allowlisted_by_safety_tips_component(&config, &gurl(visited), &gurl(canonical))
    };

    // Site A is only a canonical domain, so can't spoof anything.
    assert!(!check("http://sitea.tld", "http://sitea.tld"));
    assert!(!check("http://sitea.tld", "http://siteb.tld"));
    assert!(!check("http://sitea.tld", "http://sitee.tld"));

    // Site B can spoof sites A & B, but not other stuff.
    assert!(check("http://siteb.tld", "http://sitea.tld"));
    assert!(check("http://siteb.tld", "http://siteb.tld"));
    assert!(!check("http://siteb.tld", "http://sitec.tld"));
    assert!(!check("http://siteb.tld", "http://sited.tld"));
    assert!(!check("http://siteb.tld", "http://sitee.tld"));

    // Site C can spoof sites B and C, but not anything else.
    assert!(!check("http://sitec.tld", "http://sitea.tld"));
    assert!(check("http://sitec.tld", "http://siteb.tld"));
    assert!(check("http://sitec.tld", "http://sitec.tld"));
    assert!(!check("http://sitec.tld", "http://sited.tld"));
    assert!(!check("http://sitec.tld", "http://sitee.tld"));

    // Site D has a wildcard, and can spoof anyone.
    assert!(check("http://sited.tld", "http://sitea.tld"));
    assert!(check("http://sited.tld", "http://siteb.tld"));
    assert!(check("http://sited.tld", "http://sitec.tld"));
    assert!(check("http://sited.tld", "http://sited.tld"));
    assert!(check("http://sited.tld", "http://sitee.tld"));

    // These sites all have invalid indices in their entries. Each should
    // invalidate the relevant part of their allowlist entry (i.e. act as if
    // it's not there), rather than crashing.
    assert!(!check("http://error-cohort-index.tld", "http://sitea.tld"));
    assert!(!check(
        "http://error-canonical-index.tld",
        "http://sitea.tld"
    ));
    assert!(!check("http://error-allowed-index.tld", "http://sitea.tld"));
}

#[test]
fn test_target_url_allowlist() {
    set_safety_tip_allowlist_patterns(vec![], vec!["exa.*\\.com".to_owned()], vec![]);
    let config = get_safety_tips_remote_config_proto();
    assert!(is_target_host_allowlisted_by_safety_tips_component::<
        TestRegex,
    >(config.as_deref(), "example.com",));
    assert!(!is_target_host_allowlisted_by_safety_tips_component::<
        TestRegex,
    >(config.as_deref(), "example.org",));
}

#[test]
fn target_allowlist_requires_full_match() {
    set_safety_tip_allowlist_patterns(
        vec![],
        vec!["example\\.com".to_owned(), "foo\\.test".to_owned()],
        vec![],
    );
    assert!(is_target_allowlisted("example.com"));
    assert!(is_target_allowlisted("foo.test"));
    assert!(!is_target_allowlisted("www.example.com"));
    assert!(!is_target_allowlisted("example.com.evil.test"));
    assert!(!is_target_allowlisted("examplexcom"));
}

#[test]
fn target_allowlist_ignores_malformed_regex() {
    // The unbalanced parenthesis makes "exa(mple\\.com" invalid. It sorts before
    // "foo\\.test", so it is compiled first.
    set_safety_tip_allowlist_patterns(
        vec![],
        vec!["exa(mple\\.com".to_owned(), "foo\\.test".to_owned()],
        vec![],
    );
    assert!(is_target_allowlisted("foo.test"));
    assert!(!is_target_allowlisted("example.com"));

    set_safety_tip_allowlist_patterns(vec![], vec!["exa(mple\\.com".to_owned()], vec![]);
    assert!(!is_target_allowlisted("example.com"));

    set_safety_tip_allowlist_patterns(vec![], vec![String::new()], vec![]);
    assert!(!is_target_allowlisted("example.com"));
}

#[test]
fn target_allowlist_follows_installed_config() {
    set_safety_tip_allowlist_patterns(vec![], vec!["first\\.test".to_owned()], vec![]);
    assert!(is_target_allowlisted("first.test"));

    set_safety_tip_allowlist_patterns(vec![], vec!["second\\.test".to_owned()], vec![]);
    assert!(!is_target_allowlisted("first.test"));
    assert!(is_target_allowlisted("second.test"));

    set_safety_tip_allowlist_patterns(vec![], vec![], vec![]);
    assert!(!is_target_allowlisted("second.test"));
}

#[test]
fn target_allowlist_uses_given_config() {
    set_safety_tip_allowlist_patterns(vec![], vec!["installed\\.test".to_owned()], vec![]);

    // Entries without a regex are skipped.
    let other = SafetyTipsConfig {
        allowed_target_pattern: vec![
            HostPattern { regex: None },
            HostPattern {
                regex: Some("other\\.test".to_owned()),
            },
        ],
        ..SafetyTipsConfig::default()
    };

    assert!(is_target_host_allowlisted_by_safety_tips_component::<
        TestRegex,
    >(Some(&other), "other.test",));
    assert!(!is_target_host_allowlisted_by_safety_tips_component::<
        TestRegex,
    >(Some(&other), "installed.test",));
    assert!(is_target_allowlisted("installed.test"));
    assert!(!is_target_allowlisted("other.test"));
}

#[test]
fn url_allowlist_requires_exact_pattern() {
    set_safety_tip_allowlist_patterns(
        vec!["example.com/".to_owned(), "sitez.test/".to_owned()],
        vec![],
        vec![],
    );
    assert!(is_url_allowlisted("http://example.com"));
    assert!(is_url_allowlisted("http://example.com/path/page.html"));
    assert!(is_url_allowlisted("http://sitez.test"));

    // "example.co/" sorts immediately before "example.com/".
    assert!(!is_url_allowlisted("http://example.co"));
    // Sorts before the first entry.
    assert!(!is_url_allowlisted("http://a.test"));
    // Sorts after the last entry.
    assert!(!is_url_allowlisted("http://zzz.test"));
}

#[test]
fn test_common_words() {
    // is_common_word_in_config_proto does a binary search of sorted common
    // words.
    set_safety_tip_allowlist_patterns(
        vec![],
        vec![],
        vec![
            "common3".to_owned(),
            "common1".to_owned(),
            "common2".to_owned(),
        ],
    );
    let config = get_safety_tips_remote_config_proto();
    assert!(is_common_word_in_config_proto(config.as_deref(), "common1"));
    assert!(is_common_word_in_config_proto(config.as_deref(), "common2"));
    assert!(is_common_word_in_config_proto(config.as_deref(), "common3"));
    assert!(!is_common_word_in_config_proto(
        config.as_deref(),
        "uncommon"
    ));
}

#[test]
fn flagged_page_is_kept_in_proto() {
    // The flagged pages are not part of the allowlist, so they stay in the
    // installed config.
    let mut config = get_or_create_safety_tips_config();
    config.flagged_page.push(FlaggedPage {
        pattern: Some("flagged.tld/".to_owned()),
        r#type: Some(FlagType::BAD_REP),
    });
    set_safety_tips_remote_config_proto(Some(config));
    let installed = get_safety_tips_remote_config_proto().expect("a config is installed");
    assert_eq!(installed.flagged_page.len(), 1);
    assert_eq!(
        installed.flagged_page[0].pattern.as_deref(),
        Some("flagged.tld/")
    );
}

#[test]
fn initialize_helpers_install_config() {
    initialize_safety_tip_config();
    let installed = get_safety_tips_remote_config_proto().expect("a config is installed");
    assert_eq!(installed.version_id, Some(4));

    initialize_blank_lookalike_allowlist_for_testing();
    assert!(!is_url_allowlisted("http://example.com"));
    assert!(!is_target_allowlisted("example.com"));
}
