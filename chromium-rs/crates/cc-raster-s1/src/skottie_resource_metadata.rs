// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/paint/skottie_resource_metadata.h` and `.cc`.

use std::collections::BTreeMap;

use ui_gfx_s1::geometry::size::Size;

use crate::file_path::FilePath;

/// `SkottieResourceMetadataMap::ImageAssetMetadata`: the metadata of one image
/// asset of an animation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageAssetMetadata {
    pub resource_path: FilePath,
    /// The size in the animation file, if it gives one.
    pub size: Option<Size>,
}

impl ImageAssetMetadata {
    /// `ImageAssetMetadata(resource_path, size)`.
    pub fn new(resource_path: FilePath, size: Option<Size>) -> Self {
        Self {
            resource_path,
            size,
        }
    }
}

/// `SkottieResourceMetadataMap::Storage`: the assets by resource id, in order of
/// the id.
pub type Storage = BTreeMap<String, ImageAssetMetadata>;

/// `cc::SkottieResourceMetadataMap`: the external image assets of an animation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SkottieResourceMetadataMap {
    asset_storage: Storage,
}

impl SkottieResourceMetadataMap {
    /// `SkottieResourceMetadataMap()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `RegisterAsset`. Adds an asset, and returns true. Returns false if the
    /// `resource_id` is empty, the `resource_name` is absolute, or an asset with the
    /// same id exists already. Nothing is added then.
    pub fn register_asset(
        &mut self,
        resource_path: &str,
        resource_name: &str,
        resource_id: &str,
        size: Option<Size>,
    ) -> bool {
        debug_assert!(size.is_none_or(|size| !size.is_empty()));
        if resource_id.is_empty() {
            // The animation has an asset without a resource id.
            return false;
        }
        let resource_name_component = FilePath::from_ascii(resource_name);
        if resource_name_component.is_absolute() {
            // The resource name must be relative.
            return false;
        }
        let path = FilePath::from_ascii(resource_path).append(&resource_name_component);
        if self.asset_storage.contains_key(resource_id) {
            // The asset has a duplicate resource id.
            return false;
        }
        self.asset_storage
            .insert(resource_id.to_owned(), ImageAssetMetadata::new(path, size));
        true
    }

    /// `asset_storage()`: all external image assets.
    pub fn asset_storage(&self) -> &Storage {
        &self.asset_storage
    }
}

/// `cc::SkottieResourceIdHash`: the hash of a resource id (`base::IdType` over
/// `size_t`). The value 0 is invalid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SkottieResourceIdHash(usize);

impl SkottieResourceIdHash {
    /// `FromUnsafeValue(value)`.
    pub fn from_unsafe_value(value: usize) -> Self {
        Self(value)
    }

    /// `GetUnsafeValue()`.
    pub fn get_unsafe_value(self) -> usize {
        self.0
    }

    /// `is_valid()`: true if the value is not the invalid value 0.
    pub fn is_valid(self) -> bool {
        self.0 != 0
    }
}

/// `HashSkottieResourceId`: `base::PersistentHash` of the resource id.
pub fn hash_skottie_resource_id(resource_id: &str) -> SkottieResourceIdHash {
    SkottieResourceIdHash::from_unsafe_value(persistent_hash(resource_id.as_bytes()) as usize)
}

/// `base::PersistentHash` (`SuperFastHash` of `base/third_party/superfasthash`).
/// Its values are stored, so it must not change.
fn persistent_hash(data: &[u8]) -> u32 {
    if data.is_empty() {
        return 0;
    }
    let len = data.len();
    // The 16-bit word at `at`, with the lower byte first.
    let get16 = |at: usize| -> u32 {
        let low = u32::from(data.get(at).copied().unwrap_or(0));
        let high = u32::from(data.get(at + 1).copied().unwrap_or(0));
        (high << 8).wrapping_add(low)
    };
    // The signed byte at `at`, as a u32.
    let signed_byte = |at: usize| -> u32 {
        let byte = data.get(at).copied().unwrap_or(0);
        i32::from(byte as i8) as u32
    };

    let mut hash = len as u32;
    let rem = len & 3;
    let words = len >> 2;

    // The main loop.
    for word in 0..words {
        let at = word * 4;
        hash = hash.wrapping_add(get16(at));
        let tmp = (get16(at + 2) << 11) ^ hash;
        hash = (hash << 16) ^ tmp;
        hash = hash.wrapping_add(hash >> 11);
    }

    // The end cases.
    let tail = words * 4;
    match rem {
        3 => {
            hash = hash.wrapping_add(get16(tail));
            hash ^= hash << 16;
            hash ^= signed_byte(tail + 2) << 18;
            hash = hash.wrapping_add(hash >> 11);
        }
        2 => {
            hash = hash.wrapping_add(get16(tail));
            hash ^= hash << 11;
            hash = hash.wrapping_add(hash >> 17);
        }
        1 => {
            hash = hash.wrapping_add(signed_byte(tail));
            hash ^= hash << 10;
            hash = hash.wrapping_add(hash >> 1);
        }
        _ => {}
    }

    // Force avalanching of the final bits.
    hash ^= hash << 3;
    hash = hash.wrapping_add(hash >> 5);
    hash ^= hash << 4;
    hash = hash.wrapping_add(hash >> 17);
    hash ^= hash << 25;
    hash = hash.wrapping_add(hash >> 6);
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_assets_with_joined_paths() {
        let mut map = SkottieResourceMetadataMap::new();
        assert!(map.register_asset(
            "test-resource-path-1",
            "test-resource-name-1",
            "test-resource-id-1",
            Some(Size::new(100, 100)),
        ));
        assert!(map.register_asset(
            "test-resource-path-2",
            "test-resource-name-2",
            "test-resource-id-2",
            None,
        ));
        let storage = map.asset_storage();
        assert_eq!(storage.len(), 2);
        assert_eq!(
            storage.get("test-resource-id-1"),
            Some(&ImageAssetMetadata::new(
                FilePath::new("test-resource-path-1/test-resource-name-1"),
                Some(Size::new(100, 100)),
            ))
        );
        assert_eq!(
            storage.get("test-resource-id-2"),
            Some(&ImageAssetMetadata::new(
                FilePath::new("test-resource-path-2/test-resource-name-2"),
                None,
            ))
        );
    }

    #[test]
    fn rejects_duplicate_assets() {
        let mut map = SkottieResourceMetadataMap::new();
        assert!(map.register_asset(
            "test-resource-path-1",
            "test-resource-name-1",
            "test-resource-id-1",
            None
        ));
        assert!(!map.register_asset(
            "test-resource-path-2",
            "test-resource-name-2",
            "test-resource-id-1",
            None
        ));
        // The first asset is kept.
        assert_eq!(
            map.asset_storage()
                .get("test-resource-id-1")
                .map(|a| a.resource_path.value().to_owned()),
            Some("test-resource-path-1/test-resource-name-1".to_owned())
        );
    }

    #[test]
    fn rejects_empty_ids_and_absolute_names() {
        let mut map = SkottieResourceMetadataMap::new();
        assert!(!map.register_asset("test-resource-path", "test-resource-name", "", None));
        assert!(!map.register_asset("test-resource-path", "/absolute-resource-name", "", None));
        assert!(!map.register_asset("test-resource-path", "/absolute-resource-name", "id", None));
        assert!(map.asset_storage().is_empty());
    }

    #[test]
    fn hashes_match_for_equal_ids_and_differ_otherwise() {
        assert_eq!(
            hash_skottie_resource_id("test-resource-id-1"),
            hash_skottie_resource_id("test-resource-id-1")
        );
        assert_ne!(
            hash_skottie_resource_id("test-resource-id-1"),
            hash_skottie_resource_id("test-resource-id-2")
        );
    }

    #[test]
    fn persistent_hash_of_nothing_is_zero() {
        assert_eq!(persistent_hash(b""), 0);
        assert!(!hash_skottie_resource_id("").is_valid());
    }
}
