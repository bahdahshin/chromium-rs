// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use url_parse_s1::gurl;

use super::*;
use crate::safety_tip_test_utils::{
    add_safety_tip_heuristic_launch_config_for_testing, get_or_create_safety_tips_config, TestRegex,
};
use crate::safety_tips_config::{
    get_safety_tips_remote_allowlist_for_testing, get_safety_tips_remote_config_proto,
    is_common_word_in_config_proto, is_target_host_allowlisted_by_safety_tips_component,
    is_url_allowlisted_by_safety_tips_component, set_safety_tips_remote_config,
    set_safety_tips_remote_config_proto,
};
use crate::safety_tips_proto::{
    Cohort, FlaggedPage, Heuristic, HeuristicLaunchConfig, HostPattern, SafetyTipsConfig,
    UrlPattern,
};

fn add_allowed_pattern(config: &mut SafetyTipsConfig, pattern: &str, cohort_indices: &[u32]) {
    config.allowed_pattern.push(UrlPattern {
        pattern: Some(pattern.to_owned()),
        cohort_index: cohort_indices.to_vec(),
    });
}

fn add_cohort(config: &mut SafetyTipsConfig, allowed_indices: &[u32], canonical_indices: &[u32]) {
    config.cohort.push(Cohort {
        allowed_index: allowed_indices.to_vec(),
        canonical_index: canonical_indices.to_vec(),
    });
}

fn create_config() -> SafetyTipsConfig {
    let mut config = SafetyTipsConfig {
        version_id: Some(4),
        ..SafetyTipsConfig::default()
    };
    config.flagged_page.push(FlaggedPage {
        pattern: Some("flagged.tld/".to_owned()),
        r#type: None,
    });
    config.allowed_target_pattern.push(HostPattern {
        regex: Some("target\\.tld".to_owned()),
    });
    config.common_word.push("common".to_owned());
    config.launch_config.push(HeuristicLaunchConfig {
        heuristic: None,
        launch_percentage: Some(50),
    });

    // `allowed_pattern` must stay sorted. The first three entries refer to a
    // cohort with an invalid allowed index, a cohort with an invalid canonical
    // index, and an invalid cohort.
    add_allowed_pattern(&mut config, "error-allowed-index.tld/", &[0]);
    add_allowed_pattern(&mut config, "error-canonical-index.tld/", &[1]);
    add_allowed_pattern(&mut config, "error-cohort-index.tld/", &[100]);
    add_allowed_pattern(&mut config, "siteb.tld/", &[2]);
    add_allowed_pattern(&mut config, "sitec.tld/", &[3]);
    // Entries without cohorts may spoof any site.
    add_allowed_pattern(&mut config, "sited.tld/", &[]);
    add_allowed_pattern(&mut config, "sitef.tld/path/", &[]);
    // Only the first of equal entries counts, so sitez.tld may only spoof
    // itself.
    add_allowed_pattern(&mut config, "sitez.tld/", &[4]);
    add_allowed_pattern(&mut config, "sitez.tld/", &[]);

    config.canonical_pattern.push(UrlPattern {
        pattern: Some("sitea.tld/".to_owned()),
        cohort_index: vec![],
    });

    add_cohort(&mut config, &[100], &[]);
    add_cohort(&mut config, &[], &[100]);
    // siteb.tld and sitea.tld.
    add_cohort(&mut config, &[3], &[0]);
    // siteb.tld and sitec.tld.
    add_cohort(&mut config, &[3, 4], &[]);
    // sitez.tld.
    add_cohort(&mut config, &[7], &[]);
    config
}

fn install_with_allowlist(config: &SafetyTipsConfig) {
    let mut installed = Box::new(config.clone());
    let allowlist = FlatSafetyTipsAllowlist::extract_from(&mut installed);
    set_safety_tips_remote_config(Some(installed), Some(allowlist));
}

fn is_allowlisted(visited: &str, canonical: &str) -> bool {
    let proto = get_safety_tips_remote_config_proto().expect("a config is installed");
    is_url_allowlisted_by_safety_tips_component(&proto, &gurl(visited), &gurl(canonical))
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn matches_proto_lookup() {
    let reference = create_config();
    install_with_allowlist(&reference);
    let installed = get_safety_tips_remote_config_proto().expect("a config is installed");
    // The installed config no longer holds the allowlist, so its lookups use
    // the extracted one. `reference` isn't the installed config, so it is
    // looked up as a proto.
    assert_eq!(0, installed.allowed_pattern.len());

    let urls = [
        "http://sitea.tld/",
        "http://siteb.tld/",
        "http://sub.siteb.tld/",
        "http://sitec.tld/",
        "http://sited.tld/",
        "http://sitee.tld/",
        "http://sitef.tld/path/x",
        "http://sitef.tld/other",
        "http://sitez.tld/",
        "http://error-allowed-index.tld/",
        "http://error-canonical-index.tld/",
        "http://error-cohort-index.tld/",
    ];
    for visited in urls {
        for canonical in urls {
            let from_proto = is_url_allowlisted_by_safety_tips_component(
                &reference,
                &gurl(visited),
                &gurl(canonical),
            );
            let from_flat = is_url_allowlisted_by_safety_tips_component(
                &installed,
                &gurl(visited),
                &gurl(canonical),
            );
            assert_eq!(from_proto, from_flat, "{visited} spoofing {canonical}");
        }
    }

    // Makes sure that the comparison above covers both results.
    assert!(is_allowlisted("http://siteb.tld/", "http://sitea.tld/"));
    assert!(is_allowlisted("http://sub.siteb.tld/", "http://sitea.tld/"));
    assert!(!is_allowlisted("http://sitec.tld/", "http://sitea.tld/"));
    assert!(is_allowlisted("http://sitec.tld/", "http://siteb.tld/"));
    assert!(is_allowlisted("http://sited.tld/", "http://sitee.tld/"));
    assert!(is_allowlisted(
        "http://sitef.tld/path/x",
        "http://sitee.tld/"
    ));
    assert!(!is_allowlisted(
        "http://sitef.tld/other",
        "http://sitee.tld/"
    ));
    assert!(is_allowlisted("http://sitez.tld/", "http://sitez.tld/"));
    assert!(!is_allowlisted("http://sitez.tld/", "http://sitea.tld/"));
    assert!(!is_allowlisted(
        "http://error-cohort-index.tld/",
        "http://sitea.tld/"
    ));
}

#[test]
fn extract_from_frees_only_allowlist_fields() {
    let mut config = create_config();
    let mut expected = config.clone();
    expected.allowed_pattern.clear();
    expected.canonical_pattern.clear();
    expected.cohort.clear();

    let _allowlist = FlatSafetyTipsAllowlist::extract_from(&mut config);
    assert_eq!(expected, config);

    // Clearing a repeated field would keep its elements allocated for reuse.
    assert_eq!(0, config.allowed_pattern.capacity());
    assert_eq!(0, config.canonical_pattern.capacity());
    assert_eq!(0, config.cohort.capacity());
}

#[test]
fn installed_config_keeps_other_fields() {
    install_with_allowlist(&create_config());
    let installed = get_safety_tips_remote_config_proto().expect("a config is installed");
    assert!(is_target_host_allowlisted_by_safety_tips_component::<
        TestRegex,
    >(Some(&installed), "target.tld",));
    assert!(is_common_word_in_config_proto(Some(&installed), "common"));
}

#[test]
fn computes_canonical_patterns_only_when_needed() {
    let mut config = create_config();
    let allowlist = FlatSafetyTipsAllowlist::extract_from(&mut config);

    let calls = std::cell::Cell::new(0);
    let is_allowlisted = |patterns: &[String]| {
        allowlist.is_url_allowlisted(patterns, &|| {
            calls.set(calls.get() + 1);
            vec!["sitea.tld/".to_owned()]
        })
    };

    // No entry matches.
    assert!(!is_allowlisted(&strings(&["sitee.tld/"])));
    // The entry may spoof any site.
    assert!(is_allowlisted(&strings(&["sited.tld/"])));
    // The entry only refers to an invalid cohort.
    assert!(!is_allowlisted(&strings(&["error-cohort-index.tld/"])));
    assert_eq!(0, calls.get());

    // Both entries refer to cohorts, but only the second one's includes
    // sitea.tld.
    assert!(is_allowlisted(&strings(&["sitec.tld/", "siteb.tld/"])));
    assert_eq!(1, calls.get());
}

#[test]
fn set_config_proto_extracts_allowlist() {
    set_safety_tips_remote_config_proto(Some(Box::new(create_config())));
    let installed = get_safety_tips_remote_config_proto().expect("a config is installed");
    assert_eq!(0, installed.allowed_pattern.len());
    assert_eq!(0, installed.canonical_pattern.len());
    assert_eq!(0, installed.cohort.len());
    assert!(is_allowlisted("http://siteb.tld/", "http://sitea.tld/"));
    assert!(is_allowlisted("http://sited.tld/", "http://sitea.tld/"));

    let mut config = Box::new(SafetyTipsConfig::default());
    add_allowed_pattern(&mut config, "sitee.tld/", &[]);
    set_safety_tips_remote_config_proto(Some(config));
    assert!(is_allowlisted("http://sitee.tld/", "http://sitea.tld/"));
    assert!(!is_allowlisted("http://sited.tld/", "http://sitea.tld/"));

    set_safety_tips_remote_config_proto(None);
    assert!(get_safety_tips_remote_config_proto().is_none());
    assert!(get_safety_tips_remote_allowlist_for_testing().is_none());
}

#[test]
fn test_helpers_keep_allowlist() {
    let original = create_config();
    install_with_allowlist(&original);
    assert_eq!(original, *get_or_create_safety_tips_config());

    add_safety_tip_heuristic_launch_config_for_testing(
        Heuristic::HEURISTIC_CHARACTER_SWAP_TOP_SITES,
        100,
    );
    let installed = get_safety_tips_remote_config_proto().expect("a config is installed");
    assert_eq!(2, installed.launch_config.len());
    assert!(is_allowlisted("http://siteb.tld/", "http://sitea.tld/"));
}
