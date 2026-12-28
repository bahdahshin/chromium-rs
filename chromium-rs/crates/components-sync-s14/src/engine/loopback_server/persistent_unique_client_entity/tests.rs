// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `persistent_unique_client_entity_unittest.cc`.

use chromium_proto::components::sync::protocol::entity_specifics::{
    EntitySpecifics, EntitySpecifics_SpecificsVariantOneof,
};
use chromium_proto::components::sync::protocol::preference_specifics::PreferenceSpecifics;
use chromium_proto::components::sync::protocol::sync_entity::SyncEntity;
use chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics;
use components_sync_base_2::data_type::DataType;
use components_sync_s1::base::client_tag_hash::ClientTagHash;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_s1::primitives::{HashState, HmacState};
use crypto_s1::reference::{digest, hmac, Alg};
use sync_engine_loopback_server_1::entity_id::create_id;

use super::PersistentUniqueClientEntity;

/// The SHA-1 and HMAC-SHA-1 that the tests need, from the reference
/// implementation of `crypto-s1`. The tests hash only with SHA-1, so `md5_start`
/// is never called, and the reference set has no MD5.
#[derive(Clone, Default)]
struct ReferenceObsolete;

/// A hash that collects its input, and computes the digest when it finishes.
#[derive(Clone)]
struct Collected {
    alg: Alg,
    key: Option<Vec<u8>>,
    data: Vec<u8>,
}

impl Collected {
    fn compute(&self) -> Vec<u8> {
        match &self.key {
            Some(key) => hmac(self.alg, key, &self.data),
            None => digest(self.alg, &self.data),
        }
    }
}

impl HashState for Collected {
    fn update(&mut self, data: &[u8]) {
        self.data.extend_from_slice(data);
    }

    fn finish(&mut self) -> Vec<u8> {
        self.compute()
    }

    fn digest_size(&self) -> usize {
        self.alg.digest_len()
    }

    fn clone_state(&self) -> Box<dyn HashState> {
        Box::new(self.clone())
    }
}

impl HmacState for Collected {
    fn update(&mut self, data: &[u8]) {
        self.data.extend_from_slice(data);
    }

    fn finish(&mut self) -> Vec<u8> {
        self.compute()
    }
}

impl ObsoletePrimitives for ReferenceObsolete {
    fn sha1_start(&self) -> Box<dyn HashState> {
        Box::new(Collected {
            alg: Alg::Sha1,
            key: None,
            data: Vec::new(),
        })
    }

    fn md5_start(&self) -> Box<dyn HashState> {
        panic!("MD5 is not used by these tests")
    }

    fn hmac_sha1_start(&self, key: &[u8]) -> Box<dyn HmacState> {
        Box::new(Collected {
            alg: Alg::Sha1,
            key: Some(key.to_vec()),
            data: Vec::new(),
        })
    }
}

fn preference_specifics() -> EntitySpecifics {
    EntitySpecifics {
        specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::Preference(
            PreferenceSpecifics::default(),
        )),
        ..EntitySpecifics::default()
    }
}

fn user_event_specifics() -> EntitySpecifics {
    EntitySpecifics {
        specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::UserEvent(
            UserEventSpecifics::default(),
        )),
        ..EntitySpecifics::default()
    }
}

#[test]
fn create_from_entity() {
    let mut entity = SyncEntity {
        specifics: Some(preference_specifics()),
        ..SyncEntity::default()
    };
    // Normal types need a client tag hash.
    assert!(PersistentUniqueClientEntity::create_from_entity(&entity, 0).is_none());
    entity.client_tag_hash = Some("tag".to_owned());
    assert!(PersistentUniqueClientEntity::create_from_entity(&entity, 0).is_some());

    // A commit-only type should also have a client tag hash.
    entity.specifics = Some(user_event_specifics());
    assert!(PersistentUniqueClientEntity::create_from_entity(&entity, 0).is_some());
    entity.client_tag_hash = None;
    assert!(PersistentUniqueClientEntity::create_from_entity(&entity, 0).is_none());
}

#[test]
fn create_from_entity_with_no_specifics() {
    let entity = SyncEntity {
        client_tag_hash: Some("tag".to_owned()),
        ..SyncEntity::default()
    };
    // Without specifics there is no data type, so there is no entity.
    assert!(PersistentUniqueClientEntity::create_from_entity(&entity, 0).is_none());
}

#[test]
fn create_from_specifics_for_testing() {
    let primitives = ReferenceObsolete;
    let Some(entity) = PersistentUniqueClientEntity::create_from_specifics_for_testing(
        &primitives,
        "somename",
        "someclienttag",
        &preference_specifics(),
        0,
        0,
    ) else {
        panic!("the entity is made");
    };
    assert_eq!(entity.name(), "somename");
    assert_eq!(entity.data_type(), DataType::Preferences);
    let client_tag_hash =
        ClientTagHash::from_unhashed(&primitives, DataType::Preferences, b"someclienttag");
    let expected_id = create_id(
        DataType::Preferences,
        &String::from_utf8_lossy(client_tag_hash.value()),
        0,
    );
    assert_eq!(Some(entity.id().to_owned()), expected_id);
}
