// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/structured/lib/key_data_file_delegate_unittest.cc`.
//!
//! The C++ tests read and write a real file through `PersistentProto`. Here
//! the file is a shared cell, `FakeStore` keeps the proto and copies it to the
//! cell on every queued write, and a read gives the cell's content back. That
//! stands in for the file: the C++ `Wait()` (run until idle) is the same as the
//! write that `queue_write` makes here.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TestClock, Time, TimeDelta};
use chromium_base::token::TestRandom;
use chromium_proto::components::metrics::structured::lib::proto::key::{KeyDataProto, KeyProto};
use components_metrics_s3::structured::key_data::KeyData;
use components_metrics_s3::structured::persistent_proto_internal::ReadStatus;
use crypto_s1::reference::ReferencePrimitives;

use super::{KeyDataFileDelegate, KeyDataStore};

/// 32 byte long test key, matching the size of a real key.
const KEY: &str = "abcdefghijklmnopqrstuvwxyzabcdef";

/// The name hash of "TestProjectOne".
const PROJECT_ONE_HASH: u64 = 16881314472396226433;

/// The name hash of "TestProjectTwo".
const PROJECT_TWO_HASH: u64 = 5876808001962504629;

/// The name hash of "TestMetricOne".
const METRIC_ONE_HASH: u64 = 637929385654885975;

/// The name hash of "TestMetricTwo".
const METRIC_TWO_HASH: u64 = 14083999144141567134;

/// The hex-encoded first 8 bytes of SHA256(KEY), ie. the user ID for KEY.
const USER_ID: &str = "2070DF23E0D95759";

const VALUE_ONE: &str = "value one";
const VALUE_TWO: &str = "value two";
const VALUE_ONE_HASH: &str = "805B8790DC69B773";
const VALUE_TWO_HASH: &str = "87CEF12FB15E0B3A";

fn key_rotation_period() -> TimeDelta {
    TimeDelta::from_days(90)
}

/// `HashToHex`: the native-endian bytes of `hash`, in hex.
fn hash_to_hex(hash: u64) -> String {
    chromium_base::strings::hex_encode(&hash.to_ne_bytes())
}

/// The file. `None` when there is no file.
type Disk = Rc<RefCell<Option<KeyDataProto>>>;

/// The keys of one `PersistentProto`. Each queued write copies them to the file.
struct FakeStore {
    memory: KeyDataProto,
    disk: Disk,
}

impl FakeStore {
    fn write(&self) {
        *self.disk.borrow_mut() = Some(self.memory.clone());
    }
}

impl KeyDataStore for FakeStore {
    fn proto(&self) -> &KeyDataProto {
        &self.memory
    }

    fn proto_mut(&mut self) -> &mut KeyDataProto {
        &mut self.memory
    }

    fn queue_write(&mut self) {
        self.write();
    }

    fn purge(&mut self) {
        self.memory = KeyDataProto::default();
        *self.disk.borrow_mut() = None;
    }

    fn start_write_for_testing(&mut self) {
        self.write();
    }
}

/// The test fixture: the clock, the random numbers, the file and the keys.
struct Fixture {
    clock: Rc<TestClock>,
    random: Rc<TestRandom>,
    histograms: Histograms,
    disk: Disk,
    key_data: Option<KeyData>,
}

impl Fixture {
    fn new() -> Self {
        let clock = Rc::new(TestClock::default());
        // Move the mock date forward from day 0, because KeyDataFileDelegate
        // assumes that day 0 is a bug.
        clock.advance(TimeDelta::from_days(1000));
        Self {
            clock,
            random: Rc::new(TestRandom(std::cell::Cell::new(1))),
            histograms: Histograms::default(),
            disk: Rc::new(RefCell::new(None)),
            key_data: None,
        }
    }

    fn reset_key_data(&mut self) {
        self.key_data = None;
    }

    /// `ResetState()`: no keys, and no file.
    fn reset_state(&mut self) {
        self.reset_key_data();
        *self.disk.borrow_mut() = None;
        assert!(self.disk.borrow().is_none());
    }

    /// `MakeKeyDataFileDelegate()`: the file is read, and the keys are made.
    fn make_key_data_file_delegate(&mut self) {
        let (memory, status) = match self.disk.borrow().as_ref() {
            Some(proto) => (proto.clone(), ReadStatus::Ok),
            None => (KeyDataProto::default(), ReadStatus::Missing),
        };
        let store = FakeStore {
            memory,
            disk: self.disk.clone(),
        };
        let mut delegate = KeyDataFileDelegate::new(
            store,
            self.random.clone(),
            self.histograms.clone(),
            Box::new(|| {}),
        );
        delegate.on_read(status);
        let clock: Rc<dyn Clock> = self.clock.clone();
        let random: Rc<dyn chromium_base::token::Random> = self.random.clone();
        let primitives: Rc<dyn crypto_s1::primitives::Primitives> = Rc::new(ReferencePrimitives);
        self.key_data = Some(KeyData::new(Box::new(delegate), clock, random, primitives));
    }

    /// `SaveKeyData()`. The fake store copies every queued write to the file,
    /// so the file is current; the file must exist.
    fn save_key_data(&self) {
        assert!(self.disk.borrow().is_some(), "the file must exist");
    }

    fn today(&self) -> TimeDelta {
        self.clock.now() - Time::UNIX_EPOCH
    }

    /// `GetKey()`: reads the key of `project_name_hash` from the file. Fails if
    /// there is no such key.
    fn get_key(&self, project_name_hash: u64) -> KeyProto {
        let disk = self.disk.borrow();
        let proto = disk.as_ref().expect("the file exists");
        proto
            .keys
            .get(&project_name_hash)
            .cloned()
            .expect("the key exists")
    }

    /// `SetupKey()`: writes a file with one key.
    fn setup_key(
        &mut self,
        project_name_hash: u64,
        key: &str,
        last_rotation: TimeDelta,
        rotation_period: TimeDelta,
    ) {
        assert!(self.key_data.is_none());
        let mut proto = KeyDataProto::default();
        let key_proto = proto.keys.entry(project_name_hash).or_default();
        key_proto.key = Some(key.to_string());
        key_proto.last_rotation = Some(last_rotation.in_days());
        key_proto.rotation_period = Some(rotation_period.in_days());
        *self.disk.borrow_mut() = Some(proto);
    }

    fn key_data(&mut self) -> &mut KeyData {
        self.key_data.as_mut().expect("the keys were made")
    }

    /// `ExpectNoErrors()`.
    fn expect_no_errors(&self) {
        assert_eq!(
            self.histograms.total("UMA.StructuredMetrics.InternalError"),
            0
        );
        assert_eq!(
            self.histograms
                .total("UMA.StructuredMetrics.InternalError2"),
            0
        );
    }
}

#[test]
fn generates_keys_for_projects() {
    let mut f = Fixture::new();
    f.make_key_data_file_delegate();
    f.key_data().id(PROJECT_ONE_HASH, key_rotation_period());
    f.key_data().id(PROJECT_TWO_HASH, key_rotation_period());
    f.save_key_data();

    let key_one = f.get_key(PROJECT_ONE_HASH).key().to_string();
    let key_two = f.get_key(PROJECT_TWO_HASH).key().to_string();

    assert_eq!(key_one.len(), 32);
    assert_eq!(key_two.len(), 32);
    assert_ne!(key_one, key_two);
    f.expect_no_errors();
}

#[test]
fn generates_distinct_keys() {
    let mut f = Fixture::new();
    let mut keys = std::collections::BTreeSet::new();
    for _ in 1..=10 {
        f.reset_state();
        f.make_key_data_file_delegate();
        f.key_data().id(PROJECT_ONE_HASH, key_rotation_period());
        f.save_key_data();
        keys.insert(f.get_key(PROJECT_ONE_HASH).key().to_string());
    }
    f.expect_no_errors();
    assert_eq!(keys.len(), 10);
}

#[test]
fn reuse_existing_keys() {
    let mut f = Fixture::new();
    f.make_key_data_file_delegate();
    let id_one = f.key_data().id(PROJECT_ONE_HASH, key_rotation_period());
    f.save_key_data();
    let key_one = f.get_key(PROJECT_ONE_HASH).key().to_string();

    f.reset_key_data();
    f.make_key_data_file_delegate();
    let id_two = f.key_data().id(PROJECT_ONE_HASH, key_rotation_period());
    f.save_key_data();
    let key_two = f.get_key(PROJECT_ONE_HASH).key().to_string();

    assert_eq!(id_one, id_two);
    assert_eq!(key_one, key_two);
}

#[test]
fn different_events_different_hashes() {
    let mut f = Fixture::new();
    f.make_key_data_file_delegate();
    let one = f.key_data().hmac_metric(
        PROJECT_ONE_HASH,
        METRIC_ONE_HASH,
        b"value",
        key_rotation_period(),
    );
    let two = f.key_data().hmac_metric(
        PROJECT_TWO_HASH,
        METRIC_ONE_HASH,
        b"value",
        key_rotation_period(),
    );
    assert_ne!(one, two);
    f.expect_no_errors();
}

#[test]
fn different_metrics_different_hashes() {
    let mut f = Fixture::new();
    f.make_key_data_file_delegate();
    let one = f.key_data().hmac_metric(
        PROJECT_ONE_HASH,
        METRIC_ONE_HASH,
        b"value",
        key_rotation_period(),
    );
    let two = f.key_data().hmac_metric(
        PROJECT_ONE_HASH,
        METRIC_TWO_HASH,
        b"value",
        key_rotation_period(),
    );
    assert_ne!(one, two);
    f.expect_no_errors();
}

#[test]
fn different_values_different_hashes() {
    let mut f = Fixture::new();
    f.make_key_data_file_delegate();
    let one = f.key_data().hmac_metric(
        PROJECT_ONE_HASH,
        METRIC_ONE_HASH,
        b"first",
        key_rotation_period(),
    );
    let two = f.key_data().hmac_metric(
        PROJECT_ONE_HASH,
        METRIC_ONE_HASH,
        b"second",
        key_rotation_period(),
    );
    assert_ne!(one, two);
    f.expect_no_errors();
}

#[test]
fn check_user_ids() {
    let mut f = Fixture::new();
    let today = f.today();
    f.setup_key(PROJECT_ONE_HASH, KEY, today, key_rotation_period());
    f.make_key_data_file_delegate();
    let id_one = f.key_data().id(PROJECT_ONE_HASH, key_rotation_period());
    assert_eq!(hash_to_hex(id_one), USER_ID);
    let id_two = f.key_data().id(PROJECT_TWO_HASH, key_rotation_period());
    assert_ne!(hash_to_hex(id_two), USER_ID);
    f.expect_no_errors();
}

#[test]
fn check_hashes() {
    let mut f = Fixture::new();
    let today = f.today();
    f.setup_key(PROJECT_ONE_HASH, KEY, today, key_rotation_period());
    f.make_key_data_file_delegate();
    let one = f.key_data().hmac_metric(
        PROJECT_ONE_HASH,
        METRIC_ONE_HASH,
        VALUE_ONE.as_bytes(),
        key_rotation_period(),
    );
    assert_eq!(hash_to_hex(one), VALUE_ONE_HASH);
    let two = f.key_data().hmac_metric(
        PROJECT_ONE_HASH,
        METRIC_TWO_HASH,
        VALUE_TWO.as_bytes(),
        key_rotation_period(),
    );
    assert_eq!(hash_to_hex(two), VALUE_TWO_HASH);
    f.expect_no_errors();
}

#[test]
fn keys_rotated() {
    let mut f = Fixture::new();
    let start_day = f.today();
    f.setup_key(PROJECT_ONE_HASH, KEY, start_day, key_rotation_period());
    f.make_key_data_file_delegate();
    let first_id = f.key_data().id(PROJECT_ONE_HASH, key_rotation_period());
    assert_eq!(
        f.key_data()
            .last_key_rotation(PROJECT_ONE_HASH)
            .expect("the key exists")
            .in_days(),
        start_day.in_days()
    );

    // Not yet rotated.
    {
        f.clock
            .advance(key_rotation_period() - TimeDelta::from_days(1));
        assert_eq!(
            f.key_data().id(PROJECT_ONE_HASH, key_rotation_period()),
            first_id
        );
        assert_eq!(
            f.key_data()
                .last_key_rotation(PROJECT_ONE_HASH)
                .expect("the key exists")
                .in_days(),
            start_day.in_days()
        );
        f.save_key_data();
        assert_eq!(
            f.get_key(PROJECT_ONE_HASH).last_rotation(),
            start_day.in_days()
        );
    }

    // Rotated once.
    {
        f.clock
            .advance(key_rotation_period() + TimeDelta::from_days(1));
        assert_ne!(
            f.key_data().id(PROJECT_ONE_HASH, key_rotation_period()),
            first_id
        );
        f.save_key_data();
        let expected_last_key_rotation = start_day + TimeDelta::from_days(180);
        assert_eq!(
            f.get_key(PROJECT_ONE_HASH).last_rotation(),
            expected_last_key_rotation.in_days()
        );
        assert_eq!(
            f.key_data()
                .last_key_rotation(PROJECT_ONE_HASH)
                .expect("the key exists")
                .in_days(),
            expected_last_key_rotation.in_days()
        );
        assert_eq!(
            f.get_key(PROJECT_ONE_HASH).rotation_period(),
            key_rotation_period().in_days()
        );
    }

    // Rotated twice more.
    {
        f.clock.advance(TimeDelta::from_days(180));
        f.key_data().id(PROJECT_ONE_HASH, key_rotation_period());
        f.save_key_data();
        let expected_last_key_rotation = start_day + TimeDelta::from_days(360);
        assert_eq!(
            f.get_key(PROJECT_ONE_HASH).last_rotation(),
            expected_last_key_rotation.in_days()
        );
        assert_eq!(
            f.key_data()
                .last_key_rotation(PROJECT_ONE_HASH)
                .expect("the key exists")
                .in_days(),
            expected_last_key_rotation.in_days()
        );
    }
}

#[test]
fn keys_with_updated_rotations() {
    let mut f = Fixture::new();
    let first_key_rotation_period = TimeDelta::from_days(60);
    let start_day = f.today();
    f.setup_key(PROJECT_ONE_HASH, KEY, start_day, first_key_rotation_period);
    f.make_key_data_file_delegate();
    let first_id = f.key_data().id(PROJECT_ONE_HASH, first_key_rotation_period);
    assert_eq!(
        f.key_data()
            .last_key_rotation(PROJECT_ONE_HASH)
            .expect("the key exists")
            .in_days(),
        start_day.in_days()
    );

    let new_key_rotation_period = TimeDelta::from_days(50);
    f.clock
        .advance(new_key_rotation_period + TimeDelta::from_days(1));
    let second_id = f.key_data().id(PROJECT_ONE_HASH, new_key_rotation_period);
    assert_ne!(first_id, second_id);
    f.save_key_data();

    let expected_last_key_rotation = start_day + new_key_rotation_period;
    assert_eq!(
        f.get_key(PROJECT_ONE_HASH).last_rotation(),
        expected_last_key_rotation.in_days()
    );
    assert_eq!(
        f.key_data()
            .last_key_rotation(PROJECT_ONE_HASH)
            .expect("the key exists")
            .in_days(),
        expected_last_key_rotation.in_days()
    );
}

#[test]
fn write_now_for_testing_writes_the_file() {
    // Not a C++ test: `WriteNowForTesting` of the delegate itself, without
    // `KeyData`, which owns the delegate in the tests above.
    let disk: Disk = Rc::new(RefCell::new(None));
    let store = FakeStore {
        memory: KeyDataProto::default(),
        disk: disk.clone(),
    };
    let random = Rc::new(TestRandom(std::cell::Cell::new(7)));
    let mut delegate =
        KeyDataFileDelegate::new(store, random, Histograms::default(), Box::new(|| {}));
    delegate.on_read(ReadStatus::Missing);
    assert!(disk.borrow().is_none());
    delegate.write_now_for_testing();
    assert!(disk.borrow().is_some());
}
