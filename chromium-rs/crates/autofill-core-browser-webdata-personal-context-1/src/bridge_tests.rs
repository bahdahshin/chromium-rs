// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the first group of tests in
//! personal_context_entity_metadata_sync_bridge_unittest.cc. The fakes replace
//! the in-memory `DataTypeStore`, the mock change processor, the OS crypt
//! encryptor and the observer. The encryptor is a reversible test transform,
//! not real encryption.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::bridge::{Observer, PersonalContextEntityMetadataSyncBridge};
use crate::env::Environment;
use crate::proto::AutofillEntitySuppressionSpecifics;
use crate::sync::{
    ChangeAction, ChangeProcessor, DataOp, DataRecord, DataTypeStore, Encryptor, EntityChange,
    EntityData, EntitySpecifics, MetadataBatch, MetadataChangeList, ModelError, WriteBatch,
};
use crate::test_support::{attribute_type, entity_type, FakeEnv};
use crate::util::{
    create_entity_data_from_entity_suppression_hash, create_entity_suppression_hash_from_specifics,
    create_specifics_from_entity_suppression_hash, get_entity_suppression_hash, AttributeValueHash,
    EntitySuppressionEntry, EntitySuppressionHash,
};

type Bridge =
    PersonalContextEntityMetadataSyncBridge<StoreHandle, ProcessorHandle, FakeEncryptor, FakeEnv>;

const FAKE_ENCRYPTION_PREFIX: &[u8] = b"enc:";
const FAKE_ENCRYPTION_KEY: u8 = 0x5a;

/// The in-memory store. Clones share the same records.
#[derive(Clone, Default)]
struct StoreHandle(Rc<RefCell<BTreeMap<String, Vec<u8>>>>);

impl StoreHandle {
    fn keys(&self) -> Vec<String> {
        self.0.borrow().keys().cloned().collect()
    }
}

impl DataTypeStore for StoreHandle {
    fn commit_write_batch(&mut self, batch: WriteBatch) -> Option<ModelError> {
        let mut records = self.0.borrow_mut();
        for op in batch.ops {
            match op {
                DataOp::Write { key, value } => {
                    records.insert(key, value);
                }
                DataOp::Delete { key } => {
                    records.remove(&key);
                }
            }
        }
        None
    }

    fn read_all_data_and_metadata(
        &mut self,
    ) -> Result<(Vec<DataRecord>, MetadataBatch), ModelError> {
        let records = self
            .0
            .borrow()
            .iter()
            .map(|(id, value)| DataRecord {
                id: id.clone(),
                value: value.clone(),
            })
            .collect();
        Ok((records, MetadataBatch::default()))
    }

    fn delete_all_data_and_metadata(&mut self, _: MetadataChangeList) -> Option<ModelError> {
        self.0.borrow_mut().clear();
        None
    }
}

/// What the processor was asked to do. Clones share the same log.
#[derive(Default)]
struct ProcessorLog {
    not_tracking: bool,
    puts: Vec<String>,
    deletes: Vec<String>,
    errors: Vec<ModelError>,
}

#[derive(Clone, Default)]
struct ProcessorHandle(Rc<RefCell<ProcessorLog>>);

impl ProcessorHandle {
    fn puts(&self) -> Vec<String> {
        self.0.borrow().puts.clone()
    }

    fn deletes(&self) -> Vec<String> {
        self.0.borrow().deletes.clone()
    }
}

impl ChangeProcessor for ProcessorHandle {
    fn is_tracking_metadata(&self) -> bool {
        !self.0.borrow().not_tracking
    }

    fn put(&mut self, storage_key: &str, _data: EntityData, _metadata: &mut MetadataChangeList) {
        self.0.borrow_mut().puts.push(storage_key.to_string());
    }

    fn delete(&mut self, storage_key: &str, _metadata: &mut MetadataChangeList) {
        self.0.borrow_mut().deletes.push(storage_key.to_string());
    }

    fn possibly_trimmed_remote_specifics(&self, _storage_key: &str) -> EntitySpecifics {
        EntitySpecifics::default()
    }

    fn report_error(&mut self, error: ModelError) {
        self.0.borrow_mut().errors.push(error);
    }

    fn model_ready_to_sync(&mut self, _metadata: MetadataBatch) {}
}

/// A reversible test transform with a prefix. It is not encryption.
#[derive(Clone, Default)]
struct FakeEncryptor;

impl Encryptor for FakeEncryptor {
    fn is_encryption_available(&self) -> bool {
        true
    }

    fn encrypt_string(&self, plaintext: &[u8]) -> Option<Vec<u8>> {
        let mut out = FAKE_ENCRYPTION_PREFIX.to_vec();
        out.extend(plaintext.iter().map(|byte| byte ^ FAKE_ENCRYPTION_KEY));
        Some(out)
    }

    fn decrypt_string(&self, ciphertext: &[u8]) -> Option<Vec<u8>> {
        let body = ciphertext.strip_prefix(FAKE_ENCRYPTION_PREFIX)?;
        Some(body.iter().map(|byte| byte ^ FAKE_ENCRYPTION_KEY).collect())
    }
}

#[derive(Default)]
struct CountingObserver {
    count: Cell<u32>,
}

impl CountingObserver {
    fn count(&self) -> u32 {
        self.count.get()
    }
}

impl Observer for CountingObserver {
    fn on_suppressions_changed(&self) {
        self.count.set(self.count.get() + 1);
    }
}

struct Harness {
    store: StoreHandle,
    processor: ProcessorHandle,
    observer: Rc<CountingObserver>,
    // Keeps the observer alive, because the bridge holds only weak references.
    _observer_dyn: Rc<dyn Observer>,
    bridge: Bridge,
}

impl Harness {
    /// Creates a bridge over a store with `records`, and waits for the load.
    fn new(records: &[(&str, Vec<u8>)]) -> Self {
        let store = StoreHandle::default();
        for (key, value) in records {
            store.0.borrow_mut().insert(key.to_string(), value.clone());
        }
        let processor = ProcessorHandle::default();
        let observer = Rc::new(CountingObserver::default());
        let observer_dyn: Rc<dyn Observer> = observer.clone();

        let mut bridge = Bridge::new(processor.clone(), FakeEnv::default());
        bridge.add_observer(&observer_dyn);
        bridge.on_store_created(Ok(store.clone()));
        bridge.on_encryptor_ready(FakeEncryptor);

        Self {
            store,
            processor,
            observer,
            _observer_dyn: observer_dyn,
            bridge,
        }
    }
}

fn passport_entry() -> EntitySuppressionEntry {
    EntitySuppressionEntry {
        entity_type: entity_type("passport").expect("the test schema has passports"),
        attribute_hashes: BTreeMap::from([(
            attribute_type("passport", "passport_number"),
            AttributeValueHash::new([0x01; 32]),
        )]),
    }
}

fn drivers_license_entry() -> EntitySuppressionEntry {
    EntitySuppressionEntry {
        entity_type: entity_type("drivers_license").expect("the test schema has licenses"),
        attribute_hashes: BTreeMap::from([(
            attribute_type("drivers_license", "drivers_license_number"),
            AttributeValueHash::new([0x02; 32]),
        )]),
    }
}

/// The hash under which the bridge stores `entry`.
fn to_key(entry: &EntitySuppressionEntry) -> EntitySuppressionHash {
    get_entity_suppression_hash(&FakeEnv::default(), entry)
}

/// The encrypted record that the store holds for `entry` under `guid`.
fn encrypted_suppression(guid: &str, entry: &EntitySuppressionEntry) -> Vec<u8> {
    let specifics = create_specifics_from_entity_suppression_hash(
        guid,
        to_key(entry),
        FakeEnv::default().now(),
        &AutofillEntitySuppressionSpecifics::default(),
    );
    FakeEncryptor
        .encrypt_string(&specifics.serialize())
        .unwrap_or_default()
}

fn add_change(guid: &str, entry: &EntitySuppressionEntry) -> EntityChange {
    EntityChange {
        storage_key: guid.to_string(),
        action: ChangeAction::Add,
        data: create_entity_data_from_entity_suppression_hash(
            guid,
            to_key(entry),
            FakeEnv::default().now(),
            &AutofillEntitySuppressionSpecifics::default(),
        ),
    }
}

fn delete_change(guid: &str) -> EntityChange {
    EntityChange {
        storage_key: guid.to_string(),
        action: ChangeAction::Delete,
        data: EntityData::default(),
    }
}

fn first_guid(bridge: &Bridge) -> String {
    bridge
        .get_all_data_for_debugging()
        .first()
        .map(|(key, _)| key.clone())
        .unwrap_or_default()
}

#[test]
fn initial_load_from_store() {
    let entry = passport_entry();
    let h = Harness::new(&[("guid1", encrypted_suppression("guid1", &entry))]);

    assert!(h.bridge.is_loaded());
    assert_eq!(first_guid(&h.bridge), "guid1");
    assert_eq!(
        h.bridge.get_suppressions(),
        BTreeSet::from([to_key(&entry)])
    );
    assert_eq!(h.observer.count(), 1);
}

#[test]
fn initial_load_from_store_deduplicates_matching_entries_with_different_guids() {
    let entry = passport_entry();
    let h = Harness::new(&[
        ("guid1", encrypted_suppression("guid1", &entry)),
        ("guid2", encrypted_suppression("guid2", &entry)),
    ]);

    // The smaller GUID is kept. The other one is deleted, and nothing is put.
    assert!(h.processor.puts().is_empty());
    assert_eq!(h.processor.deletes(), vec!["guid2".to_string()]);
    assert_eq!(h.observer.count(), 1);
    assert_eq!(first_guid(&h.bridge), "guid1");
    assert_eq!(
        h.bridge.get_suppressions(),
        BTreeSet::from([to_key(&entry)])
    );
    assert_eq!(h.store.keys(), vec!["guid1".to_string()]);
}

#[test]
fn data_is_encrypted_in_store() {
    let mut h = Harness::new(&[]);
    let entry = passport_entry();
    assert!(h.bridge.suppress(&entry));

    let records: Vec<Vec<u8>> = h.store.0.borrow().values().cloned().collect();
    assert_eq!(records.len(), 1);
    let Some(value) = records.first() else {
        panic!("expected one record");
    };

    // Decrypting must recover the key of the suppression.
    let Some(plaintext) = FakeEncryptor.decrypt_string(value) else {
        panic!("the record must decrypt");
    };
    assert_ne!(value, &plaintext);
    let Some(specifics) = AutofillEntitySuppressionSpecifics::parse(&plaintext) else {
        panic!("the plaintext must parse");
    };
    assert_eq!(
        create_entity_suppression_hash_from_specifics(&FakeEnv::default(), &specifics),
        Some(to_key(&entry))
    );
}

#[test]
fn local_suppress() {
    let mut h = Harness::new(&[]);
    let entry = passport_entry();
    assert!(h.bridge.get_suppressions().is_empty());
    assert!(!h.bridge.is_suppressed(&entry));

    let before = h.observer.count();
    assert!(h.bridge.suppress(&entry));

    assert_eq!(h.processor.puts().len(), 1);
    assert_eq!(h.observer.count(), before + 1);
    assert_eq!(
        h.bridge.get_suppressions(),
        BTreeSet::from([to_key(&entry)])
    );
    assert!(h.bridge.is_suppressed(&entry));
}

#[test]
fn local_suppress_and_unsuppress() {
    let mut h = Harness::new(&[]);
    let entry = passport_entry();
    assert!(h.bridge.suppress(&entry));
    assert_eq!(
        h.bridge.get_suppressions(),
        BTreeSet::from([to_key(&entry)])
    );
    assert!(h.bridge.is_suppressed(&entry));
    let guid = first_guid(&h.bridge);

    let before = h.observer.count();
    assert!(h.bridge.unsuppress(&entry));

    assert_eq!(h.processor.deletes(), vec![guid]);
    assert_eq!(h.observer.count(), before + 1);
    assert!(h.bridge.get_suppressions().is_empty());
    assert!(!h.bridge.is_suppressed(&entry));
}

#[test]
fn local_unsuppress_non_existing_entry() {
    let mut h = Harness::new(&[]);
    let deletes_before = h.processor.deletes().len();
    let observer_before = h.observer.count();

    assert!(!h.bridge.unsuppress(&passport_entry()));

    assert_eq!(h.processor.deletes().len(), deletes_before);
    assert_eq!(h.observer.count(), observer_before);
}

#[test]
fn apply_incremental_sync_changes_add() {
    let mut h = Harness::new(&[]);
    let entry = passport_entry();
    assert!(h.bridge.get_suppressions().is_empty());

    let before = h.observer.count();
    h.bridge.apply_incremental_sync_changes(
        MetadataChangeList::default(),
        &[add_change("guid1", &entry)],
    );

    assert_eq!(h.observer.count(), before + 1);
    assert_eq!(
        h.bridge.get_suppressions(),
        BTreeSet::from([to_key(&entry)])
    );
}

#[test]
fn apply_incremental_sync_changes_delete() {
    let mut h = Harness::new(&[]);
    let entry1 = passport_entry();
    let entry2 = drivers_license_entry();
    h.bridge.apply_incremental_sync_changes(
        MetadataChangeList::default(),
        &[add_change("guid1", &entry1), add_change("guid2", &entry2)],
    );
    assert_eq!(
        h.bridge.get_suppressions(),
        BTreeSet::from([to_key(&entry1), to_key(&entry2)])
    );

    let before = h.observer.count();
    h.bridge
        .apply_incremental_sync_changes(MetadataChangeList::default(), &[delete_change("guid1")]);

    assert_eq!(h.observer.count(), before + 1);
    assert_eq!(
        h.bridge.get_suppressions(),
        BTreeSet::from([to_key(&entry2)])
    );
}

#[test]
fn apply_disable_sync_changes() {
    let mut h = Harness::new(&[]);
    let entry = passport_entry();
    assert!(h.bridge.suppress(&entry));
    assert_eq!(
        h.bridge.get_suppressions(),
        BTreeSet::from([to_key(&entry)])
    );

    let before = h.observer.count();
    h.bridge
        .apply_disable_sync_changes(MetadataChangeList::default());

    assert_eq!(h.observer.count(), before + 1);
    assert!(h.bridge.get_suppressions().is_empty());
    assert!(h.store.keys().is_empty());
}

#[test]
fn merge_full_sync_data_uploads_local_only_entries() {
    let entry = passport_entry();
    let mut h = Harness::new(&[("local_guid", encrypted_suppression("local_guid", &entry))]);
    assert_eq!(
        h.bridge.get_suppressions(),
        BTreeSet::from([to_key(&entry)])
    );
    assert!(h.processor.puts().is_empty());

    // The pre-existing local entry must be uploaded to Sync by the merge.
    h.bridge
        .merge_full_sync_data(MetadataChangeList::default(), &[]);

    assert_eq!(h.processor.puts(), vec!["local_guid".to_string()]);
}
