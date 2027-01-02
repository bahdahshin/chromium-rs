// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `decaying_bloom_filter.rs`, from
//! `components/gwp_asan/client/decaying_bloom_filter_unittest.cc`.

use crate::decaying_bloom_filter::DecayingBloomFilter;

const TEST_NUM_COUNTERS: usize = 64;
const TEST_NUM_HASHES: usize = 2;
const TEST_DECAY_STEPS: usize = 8;

type TestFilter = DecayingBloomFilter<TEST_NUM_COUNTERS, TEST_NUM_HASHES, TEST_DECAY_STEPS>;
type FakeHashFilter =
    DecayingBloomFilter<TEST_NUM_COUNTERS, TEST_NUM_HASHES, TEST_DECAY_STEPS, true>;

/// With the fake hash function, the hash equals the key, so `make_key(slot0,
/// slot1)` builds a key whose N-th hash slice maps to `slotN`.
const fn make_key(slot0: usize, slot1: usize) -> u64 {
    (slot0 | (slot1 << FakeHashFilter::SHIFT_WIDTH)) as u64
}

// | Key      | N=0 | N=1 |
// |----------+-----+-----|
// | kAlfa    |  16 |   8 |
// | kBravo   |  17 |   8 |  (shares slot 8 with kAlfa)
// | kCharlie |  32 |  16 |  (shares slot 16 with kAlfa)
// | kDelta   |   4 |   2 |  (disjoint from kAlfa, kBravo, kCharlie)
// | kEcho    |   1 |   0 |  (disjoint from all above)
const K_ALFA: u64 = make_key(16, 8);
const K_BRAVO: u64 = make_key(17, 8);
const K_CHARLIE: u64 = make_key(32, 16);
const K_DELTA: u64 = make_key(4, 2);
const K_ECHO: u64 = make_key(1, 0);

#[test]
fn decaying_bloom_filter_test_empty_filter_contains_nothing() {
    let filter = TestFilter::new();
    assert_eq!(filter.count_non_zero_counters_for_testing(), 0);
    assert!(!filter.contains(0));
    assert!(!filter.contains(1));
    assert!(!filter.contains(42));
}

#[test]
fn decaying_bloom_filter_test_add_and_contains_single_key() {
    let filter = TestFilter::new();
    filter.add(0);
    assert!(filter.contains(0));
    // The hash slices may collide on the same counter slot, so the count is
    // between one and the number of hashes.
    assert!(filter.count_non_zero_counters_for_testing() > 0);
    assert!(filter.count_non_zero_counters_for_testing() <= TEST_NUM_HASHES);

    filter.add(12345);
    assert!(filter.contains(12345));
    assert!(filter.contains(0));
}

#[test]
fn decaying_bloom_filter_test_eviction_after_decay_steps() {
    let filter = FakeHashFilter::new();
    // Insert kDelta at step 0 (occupies slots {4, 2}).
    filter.add(K_DELTA);
    assert!(filter.contains(K_DELTA));

    // Insert kTestDecaySteps - 1 entries of kCharlie (occupies slots {32, 16}).
    // kDelta should remain in the filter.
    for _ in 0..TEST_DECAY_STEPS - 1 {
        filter.add(K_CHARLIE);
        assert!(filter.contains(K_DELTA));
    }

    // One more addition evicts kDelta.
    filter.add(K_CHARLIE);
    assert!(!filter.contains(K_DELTA));
    assert!(filter.contains(K_CHARLIE));
}

#[test]
fn decaying_bloom_filter_test_shared_counter_reference_counting() {
    let filter = FakeHashFilter::new();
    // kAlfa sets slots {16, 8}.
    filter.add(K_ALFA);
    assert_eq!(filter.count_non_zero_counters_for_testing(), 2);
    assert!(filter.contains(K_ALFA));
    assert!(!filter.contains(K_BRAVO));

    // kBravo sets slots {17, 8}. Slot 8 now has count 2.
    filter.add(K_BRAVO);
    assert_eq!(filter.count_non_zero_counters_for_testing(), 3);
    assert!(filter.contains(K_ALFA));
    assert!(filter.contains(K_BRAVO));

    // Push kTestDecaySteps - 1 disjoint entries (kDelta: slots {4, 2}).
    // This evicts kAlfa, decrementing slots {16, 8}.
    for _ in 0..TEST_DECAY_STEPS - 1 {
        filter.add(K_DELTA);
    }

    // kAlfa should now be evicted, but kBravo must still be present.
    assert!(!filter.contains(K_ALFA));
    assert!(filter.contains(K_BRAVO));
}

#[test]
fn decaying_bloom_filter_test_add_if_not_contained() {
    let filter = FakeHashFilter::new();
    // kAlfa sets slots {16, 8}.
    assert!(filter.add_if_not_contained(K_ALFA));
    assert!(filter.contains(K_ALFA));
    assert_eq!(filter.get_counter_for_testing(16), 1);

    // Already contained: not added again.
    assert!(!filter.add_if_not_contained(K_ALFA));
    assert_eq!(filter.get_counter_for_testing(16), 1);
}

const CONCURRENT_DECAY_STEPS: usize = 512;

type ConcurrentTestFilter =
    DecayingBloomFilter<TEST_NUM_COUNTERS, TEST_NUM_HASHES, CONCURRENT_DECAY_STEPS, true>;

#[test]
fn decaying_bloom_filter_test_concurrent_add_and_contains() {
    let filter = ConcurrentTestFilter::new();
    // Add `kEcho` twice before starting worker threads.
    filter.add(K_ECHO);
    filter.add(K_ECHO);
    assert!(filter.contains(K_ECHO));
    assert_eq!(filter.get_counter_for_testing(1), 2);
    assert_eq!(filter.get_counter_for_testing(0), 2);

    // 4 threads * 128 additions = 512 additions (`kConcurrentDecaySteps`).
    // These 512 additions fill the ring buffer and evict the two `kEcho`
    // entries.
    const ADDITIONS_PER_THREAD: usize = 128;
    const KEYS: [u64; 4] = [K_ALFA, K_BRAVO, K_CHARLIE, K_DELTA];
    std::thread::scope(|scope| {
        for key in KEYS {
            let filter = &filter;
            scope.spawn(move || {
                for _ in 0..ADDITIONS_PER_THREAD {
                    filter.add(key);
                }
            });
        }
    });

    // Verify `kEcho` was evicted and its counters returned to 0.
    assert!(!filter.contains(K_ECHO));
    assert_eq!(filter.get_counter_for_testing(1), 0);
    assert_eq!(filter.get_counter_for_testing(0), 0);

    // Verify counters for the concurrent additions (none of which were evicted).
    assert_eq!(filter.get_counter_for_testing(8), 256);
    assert_eq!(filter.get_counter_for_testing(16), 256);
    assert_eq!(filter.get_counter_for_testing(17), 128);
    assert_eq!(filter.get_counter_for_testing(32), 128);
    assert_eq!(filter.get_counter_for_testing(4), 128);
    assert_eq!(filter.get_counter_for_testing(2), 128);

    // All concurrently added keys must be present.
    assert!(filter.contains(K_ALFA));
    assert!(filter.contains(K_BRAVO));
    assert!(filter.contains(K_CHARLIE));
    assert!(filter.contains(K_DELTA));

    // Non-added keys must not be present.
    assert!(!filter.contains(0));
}
