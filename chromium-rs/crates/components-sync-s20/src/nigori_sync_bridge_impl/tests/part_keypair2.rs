// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The test of the nigori bridge for regenerating a corrupted cross-user sharing
//! key pair.

use components_sync_s4::nigori::cross_user_sharing_public_private_key_pair::CrossUserSharingPublicPrivateKeyPair;

use super::fixture::Fixture;
use super::matchers::{
    has_keystore_nigori, has_public_key_version, has_public_key_version_and_value, nigori_of,
};

/// `ShouldRegenerateKeyPairIfCorrupted`: a corrupted public key is replaced with
/// a new key pair, and the local state is kept.
#[test]
fn should_regenerate_key_pair_if_corrupted() {
    let mut f = Fixture::new();
    assert!(f.perform_initial_sync_with_simple_keystore_nigori());
    let mut local_data = f.nigori_local_data();

    // Mimic a corrupted key pair: replace the public key with a new value.
    let new_key_pair = CrossUserSharingPublicPrivateKeyPair::generate_new_key_pair(&*f.lib);
    let raw_public_key = new_key_pair.get_raw_public_key(&*f.lib);
    let corrupted_public_key = raw_public_key.to_vec();
    if let Some(key) = local_data
        .nigori_model
        .as_mut()
        .and_then(|m| m.cross_user_sharing_public_key.as_mut())
    {
        key.x25519_public_key = Some(corrupted_public_key.clone());
    }

    f.processor.puts.borrow_mut().clear();
    f.mimic_restart_with_local_data(local_data);
    assert_eq!(
        f.processor
            .puts
            .borrow()
            .iter()
            .filter(|e| has_public_key_version(Some(e), 0))
            .count(),
        1
    );
    // Verify that the local state wasn't dropped.
    assert!(has_keystore_nigori(
        f.bridge().get_data_for_debugging().as_deref()
    ));
    let new_public_key = f
        .processor
        .puts
        .borrow()
        .last()
        .and_then(|e| nigori_of(e))
        .and_then(|n| n.cross_user_sharing_public_key.as_ref())
        .and_then(|k| k.x25519_public_key.clone())
        .unwrap_or_default();

    // Mimic commit completion.
    assert!(f.bridge().apply_incremental_sync_changes(None).is_none());
    // The key version and material should be consistent across the processor and
    // the bridge.
    assert!(has_public_key_version_and_value(
        f.bridge().get_data_for_debugging().as_deref(),
        0,
        &new_public_key
    ));
    assert_ne!(new_public_key, corrupted_public_key);
}
