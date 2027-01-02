// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/storage_key/storage_key_mojom_traits.h`.
//!
//! The C++ `StructTraits` specialization reads each field of a `StorageKey`
//! for serialization. Here each field is a function of the key. The two
//! `_if_third_party_enabled` fields take the [`StorageKeyEnv`] that the
//! partitioning copy needs.

use chromium_base::token::UnguessableToken;
use chromium_mojom::third_party::blink::public::mojom::storage_key::ancestor_chain_bit::AncestorChainBit;
use net_base_s1::schemeful_site::SchemefulSite;
use third_party_blink_s3::storage_key::{StorageKey, StorageKeyEnv};
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

/// `StructTraits<StorageKeyDataView, StorageKey>::origin`.
pub fn origin(key: &StorageKey) -> &Origin {
    key.origin()
}

/// `StructTraits<StorageKeyDataView, StorageKey>::top_level_site`.
pub fn top_level_site(key: &StorageKey) -> &SchemefulSite {
    key.top_level_site()
}

/// `StructTraits<StorageKeyDataView, StorageKey>::nonce`: `None` is the C++
/// empty optional.
pub fn nonce(key: &StorageKey) -> Option<&UnguessableToken> {
    key.nonce()
}

/// `StructTraits<StorageKeyDataView, StorageKey>::ancestor_chain_bit`.
pub fn ancestor_chain_bit(key: &StorageKey) -> AncestorChainBit {
    key.ancestor_chain_bit()
}

/// `StructTraits<StorageKeyDataView, StorageKey>::top_level_site_if_third_party_enabled`:
/// the top-level site that the key has once third-party storage partitioning
/// is forced on.
pub fn top_level_site_if_third_party_enabled<D: UrlFunctions>(
    key: &StorageKey,
    env: &StorageKeyEnv<'_, D>,
) -> SchemefulSite {
    key.copy_with_force_enabled_third_party_storage_partitioning(env)
        .top_level_site()
        .clone()
}

/// `StructTraits<StorageKeyDataView, StorageKey>::ancestor_chain_bit_if_third_party_enabled`.
pub fn ancestor_chain_bit_if_third_party_enabled<D: UrlFunctions>(
    key: &StorageKey,
    env: &StorageKeyEnv<'_, D>,
) -> AncestorChainBit {
    key.copy_with_force_enabled_third_party_storage_partitioning(env)
        .ancestor_chain_bit()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_key_fields_are_the_fields_of_the_key() {
        let key = StorageKey::default();
        assert_eq!(key.origin(), origin(&key));
        assert_eq!(key.top_level_site(), top_level_site(&key));
        assert_eq!(key.nonce(), nonce(&key));
        assert_eq!(key.ancestor_chain_bit(), ancestor_chain_bit(&key));
    }
}
