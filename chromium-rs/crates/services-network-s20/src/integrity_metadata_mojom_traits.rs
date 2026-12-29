// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/integrity_metadata_mojom_traits.{h,cc}`:
//! the `StructTraits` of `network::IntegrityMetadata`.

use chromium_mojom::services::network::public::mojom::integrity_algorithm::IntegrityAlgorithm;
use chromium_mojom::services::network::public::mojom::integrity_metadata::IntegrityMetadata as Wire;
use services_network_s4::integrity_metadata::IntegrityMetadata;

/// `StructTraits::algorithm`.
pub fn algorithm(metadata: &IntegrityMetadata) -> IntegrityAlgorithm {
    metadata.algorithm
}

/// `StructTraits::value`.
pub fn value(metadata: &IntegrityMetadata) -> &[u8] {
    &metadata.value
}

/// `StructTraits::Read`. The mojom struct has both fields, so the read cannot
/// fail: the C++ `ReadAlgorithm` and `ReadValue` both succeed.
pub fn read(data: Wire) -> IntegrityMetadata {
    IntegrityMetadata::new(data.algorithm, data.value)
}

/// The mojom form of a metadata entry, as the serializer writes it.
pub fn to_mojom(metadata: &IntegrityMetadata) -> Wire {
    Wire {
        algorithm: metadata.algorithm,
        value: metadata.value.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_metadata() {
        let metadata = IntegrityMetadata::new(IntegrityAlgorithm::default(), vec![1, 2, 3]);
        assert_eq!(read(to_mojom(&metadata)), metadata);
        assert_eq!(value(&metadata), &[1, 2, 3]);
    }
}
