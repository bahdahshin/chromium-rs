// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/subresource_filter/core/common/ruleset_dealer_unittest.cc`.
//!
//! The C++ fixture builds indexed rulesets with `testing::TestRulesetCreator`,
//! which runs `indexed_ruleset.cc`. No crate has that file. These tests use a
//! stand-in: the "ruleset" is a marker that names the path suffix. The dealer
//! never reads the bytes of a ruleset, so the tests check the same rules as the
//! C++ tests: which file is current, when the mapping is cached, and when it is
//! unmapped. The contents are compared as bytes, as in C++.

use std::fs::File;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use components_trusted_vault_s2::memory_mapped_ruleset::MemoryMappedRuleset;

use super::ruleset_dealer::RulesetDealer;

/// `testing::TestRuleset`: the contents of a ruleset, and a file that holds
/// them.
struct TestRuleset {
    contents: Vec<u8>,
}

impl TestRuleset {
    /// `TestRuleset::Open`: a new file with the contents, opened for reading.
    fn open(&self) -> File {
        static NEXT_FILE: AtomicUsize = AtomicUsize::new(0);
        let name = format!(
            "components-cbor-s1-ruleset-{}-{}",
            std::process::id(),
            NEXT_FILE.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(name);
        let mut file = File::create(&path).expect("create ruleset file");
        file.write_all(&self.contents).expect("write ruleset file");
        drop(file);
        let file = File::open(&path).expect("open ruleset file");
        // The open handle keeps the data, so the name is not needed again.
        let _ = std::fs::remove_file(&path);
        file
    }
}

/// `TestRulesetCreator::CreateRulesetToDisallowURLsWithPathSuffix`, as a
/// stand-in. Different suffixes give different contents.
fn ruleset_disallowing_path_suffix(suffix: &str) -> TestRuleset {
    let mut contents = b"stand-in ruleset, disallowed path suffix: ".to_vec();
    contents.extend_from_slice(suffix.as_bytes());
    TestRuleset { contents }
}

/// `SubresourceFilterRulesetDealerTest`: the fixture, with the two rulesets.
struct Fixture {
    ruleset_1: TestRuleset,
    ruleset_2: TestRuleset,
    dealer: RulesetDealer,
}

impl Fixture {
    /// `SetUp`: two rulesets, and a dealer with no file.
    fn new() -> Self {
        Self {
            ruleset_1: ruleset_disallowing_path_suffix("foo"),
            ruleset_2: ruleset_disallowing_path_suffix("bar"),
            dealer: RulesetDealer::new(),
        }
    }

    /// `ResetRulesetDealer`.
    fn reset_ruleset_dealer(&mut self) {
        self.dealer = RulesetDealer::new();
    }

    /// `has_cached_ruleset`.
    fn has_cached_ruleset(&self) -> bool {
        self.dealer.has_cached_ruleset()
    }
}

// `SubresourceFilterRulesetDealerTest.NoRuleset`.
#[test]
fn no_ruleset() {
    let mut fx = Fixture::new();
    assert!(!fx.dealer.is_ruleset_file_available());
    assert!(fx.dealer.get_ruleset().is_none());
}

// `SubresourceFilterRulesetDealerTest.MostRecentlySetRulesetIsReturned`.
#[test]
fn most_recently_set_ruleset_is_returned() {
    let mut fx = Fixture::new();
    fx.dealer.set_ruleset_file(fx.ruleset_1.open());
    assert!(fx.dealer.is_ruleset_file_available());
    let ref_to_ruleset_1 = fx.dealer.get_ruleset();

    assert!(fx.dealer.is_ruleset_file_available());
    let ref_to_ruleset_1 = ref_to_ruleset_1.expect("ruleset 1");
    assert_eq!(fx.ruleset_1.contents.as_slice(), ref_to_ruleset_1.data());

    fx.dealer.set_ruleset_file(fx.ruleset_2.open());
    assert!(fx.dealer.is_ruleset_file_available());
    let ref_to_ruleset_2 = fx.dealer.get_ruleset();

    assert!(fx.dealer.is_ruleset_file_available());
    let ref_to_ruleset_2 = ref_to_ruleset_2.expect("ruleset 2");
    assert_eq!(fx.ruleset_1.contents.as_slice(), ref_to_ruleset_1.data());
    assert_eq!(fx.ruleset_2.contents.as_slice(), ref_to_ruleset_2.data());
}

// `SubresourceFilterRulesetDealerTest.MemoryMappedRulesetIsCachedAndReused`.
#[test]
fn memory_mapped_ruleset_is_cached_and_reused() {
    let mut fx = Fixture::new();
    fx.dealer.set_ruleset_file(fx.ruleset_1.open());

    let ref_to_ruleset = fx.dealer.get_ruleset();
    let another_ref_to_ruleset = fx.dealer.get_ruleset();

    assert!(fx.dealer.is_ruleset_file_available());
    let ref_to_ruleset = ref_to_ruleset.expect("ruleset");
    let another_ref_to_ruleset = another_ref_to_ruleset.expect("ruleset");
    assert!(Arc::ptr_eq(&ref_to_ruleset, &another_ref_to_ruleset));
}

// `SubresourceFilterRulesetDealerTest.RulesetIsMemoryMappedLazily`.
#[test]
fn ruleset_is_memory_mapped_lazily() {
    let mut fx = Fixture::new();
    fx.dealer.set_ruleset_file(fx.ruleset_1.open());

    assert!(fx.dealer.is_ruleset_file_available());
    assert!(!fx.has_cached_ruleset());

    let ref_to_ruleset = fx.dealer.get_ruleset();

    assert!(fx.dealer.is_ruleset_file_available());
    assert!(ref_to_ruleset.is_some());
    assert!(fx.has_cached_ruleset());
}

// `SubresourceFilterRulesetDealerTest.RulesetIsUnmappedEagerly`.
#[test]
fn ruleset_is_unmapped_eagerly() {
    let mut fx = Fixture::new();
    fx.dealer.set_ruleset_file(fx.ruleset_1.open());

    let mut ref_to_ruleset = fx.dealer.get_ruleset();
    let mut another_ref_to_ruleset = fx.dealer.get_ruleset();

    assert!(ref_to_ruleset.is_some());
    assert!(another_ref_to_ruleset.is_some());
    assert!(fx.has_cached_ruleset());
    assert!(Arc::ptr_eq(
        ref_to_ruleset.as_ref().expect("ruleset"),
        another_ref_to_ruleset.as_ref().expect("ruleset"),
    ));

    another_ref_to_ruleset = None;

    assert!(fx.dealer.is_ruleset_file_available());
    assert!(fx.has_cached_ruleset());
    assert_eq!(
        fx.ruleset_1.contents.as_slice(),
        ref_to_ruleset.as_ref().expect("ruleset").data()
    );

    ref_to_ruleset = None;

    assert!(fx.dealer.is_ruleset_file_available());
    assert!(!fx.has_cached_ruleset());
    drop(another_ref_to_ruleset);
    drop(ref_to_ruleset);
}

// `SubresourceFilterRulesetDealerTest.RulesetIsUnmappedAndRemapped`.
#[test]
fn ruleset_is_unmapped_and_remapped() {
    let mut fx = Fixture::new();
    fx.dealer.set_ruleset_file(fx.ruleset_1.open());

    let mut ref_to_ruleset = fx.dealer.get_ruleset();

    assert!(ref_to_ruleset.is_some());
    assert!(fx.has_cached_ruleset());

    drop(ref_to_ruleset.take());

    assert!(!fx.has_cached_ruleset());

    ref_to_ruleset = fx.dealer.get_ruleset();

    assert!(fx.dealer.is_ruleset_file_available());
    assert!(fx.has_cached_ruleset());
    let mapped = ref_to_ruleset.as_ref().expect("ruleset");
    assert_eq!(fx.ruleset_1.contents.as_slice(), mapped.data());

    drop(ref_to_ruleset);

    assert!(fx.dealer.is_ruleset_file_available());
    assert!(!fx.has_cached_ruleset());
}

// `SubresourceFilterRulesetDealerTest.NewRulesetIsMappedLazilyOnUpdate`.
#[test]
fn new_ruleset_is_mapped_lazily_on_update() {
    let mut fx = Fixture::new();
    fx.dealer.set_ruleset_file(fx.ruleset_1.open());

    let ref_to_ruleset = fx.dealer.get_ruleset();

    assert!(fx.dealer.is_ruleset_file_available());
    assert!(ref_to_ruleset.is_some());
    assert!(fx.has_cached_ruleset());

    fx.dealer.set_ruleset_file(fx.ruleset_2.open());

    assert!(fx.dealer.is_ruleset_file_available());
    assert!(!fx.has_cached_ruleset());

    // Nothing explodes if the last reference to the old ruleset is dropped after
    // it is no longer cached by the dealer.
    drop(ref_to_ruleset);

    assert!(fx.dealer.is_ruleset_file_available());
    assert!(!fx.has_cached_ruleset());
}

// `SubresourceFilterRulesetDealerTest.NewRulesetRemainsCachedAfterOldRulesetIsUnmapped`.
#[test]
fn new_ruleset_remains_cached_after_old_ruleset_is_unmapped() {
    let mut fx = Fixture::new();
    fx.dealer.set_ruleset_file(fx.ruleset_1.open());

    let mut ref_to_ruleset_1 = fx.dealer.get_ruleset();

    assert!(ref_to_ruleset_1.is_some());
    assert!(fx.has_cached_ruleset());

    fx.dealer.set_ruleset_file(fx.ruleset_2.open());

    assert!(fx.dealer.is_ruleset_file_available());
    let ref_to_ruleset_2 = fx.dealer.get_ruleset();
    assert!(fx.dealer.is_ruleset_file_available());

    // The old version is dropped after the new one is cached, so this has no
    // effect on the caching.
    ref_to_ruleset_1 = None;

    assert!(fx.dealer.is_ruleset_file_available());
    let another_ref_to_ruleset_2 = fx.dealer.get_ruleset();

    assert!(fx.dealer.is_ruleset_file_available());
    assert!(fx.has_cached_ruleset());
    let ref_to_ruleset_2 = ref_to_ruleset_2.expect("ruleset 2");
    let another_ref_to_ruleset_2 = another_ref_to_ruleset_2.expect("ruleset 2");
    assert!(Arc::ptr_eq(&ref_to_ruleset_2, &another_ref_to_ruleset_2));
    assert_eq!(fx.ruleset_2.contents.as_slice(), ref_to_ruleset_2.data());
    drop(ref_to_ruleset_1);
}

// `SubresourceFilterRulesetDealerTest.RulesetDealerDestroyedBeforeRuleset`.
#[test]
fn ruleset_dealer_destroyed_before_ruleset() {
    let mut fx = Fixture::new();
    fx.dealer.set_ruleset_file(fx.ruleset_1.open());

    let ref_to_ruleset = fx.dealer.get_ruleset();

    assert!(ref_to_ruleset.is_some());
    assert!(fx.has_cached_ruleset());

    fx.reset_ruleset_dealer();

    // The ruleset outlives the dealer that mapped it.
    let ref_to_ruleset = ref_to_ruleset.expect("ruleset");
    assert_eq!(fx.ruleset_1.contents.as_slice(), ref_to_ruleset.data());

    drop(ref_to_ruleset);
}

// `SubresourceFilterRulesetDealerTest.MmapFailure`.
#[test]
fn mmap_failure() {
    let mut fx = Fixture::new();
    fx.dealer.set_ruleset_file(fx.ruleset_1.open());
    {
        let ref_to_ruleset = fx.dealer.get_ruleset();
        assert!(ref_to_ruleset.is_some());

        // Simulate subsequent mmap failures.
        MemoryMappedRuleset::set_memory_map_failures_for_testing(true);

        // Calls to get_ruleset succeed as long as the strong ref is still
        // around.
        assert!(fx.dealer.has_cached_ruleset());
        assert!(fx.dealer.get_ruleset().is_some());
    }
    assert!(!fx.dealer.has_cached_ruleset());
    assert!(fx.dealer.get_ruleset().is_none());
    MemoryMappedRuleset::set_memory_map_failures_for_testing(false);
    assert!(fx.dealer.get_ruleset().is_some());
}
