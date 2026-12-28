// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/cache_storage_side_data_writer_mojom_traits.h`.
//!
//! The header has no `.cc`. Its `CloneTraits` returns an empty
//! `PendingRemote`. `chromium-mojom` has no constructor for an empty one, so
//! the clone is `None`, as in `services::network::WrapperPendingSharedURLLoaderFactory`.

use chromium_mojom::bindings::PendingRemote;
use chromium_mojom::services::network::public::mojom::cache_storage_side_data_writer::CacheStorageSideDataWriter;
use chromium_mojom::services::network::public::mojom::url_response_head::CacheStorageSideDataWriterTag as Wire;

/// `network::CacheStorageSideDataWriterTag`. It has one value.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CacheStorageSideDataWriterTag {
    #[default]
    kDefault,
}

/// `EnumTraits<network::mojom::CacheStorageSideDataWriterTag, network::CacheStorageSideDataWriterTag>::ToMojom`.
/// The C++ casts the value 0, which is the one value of the enum.
pub fn to_mojom(_input: CacheStorageSideDataWriterTag) -> Wire {
    Wire::kDefault
}

/// `EnumTraits<...>::FromMojom`. Every input gives `kDefault`, as in C++.
pub fn from_mojom(_input: Wire) -> Option<CacheStorageSideDataWriterTag> {
    Some(CacheStorageSideDataWriterTag::kDefault)
}

/// `CloneTraits<PendingRemote<network::mojom::CacheStorageSideDataWriter>>::Clone`.
/// It returns an empty pending remote whatever the input is, which is `None` here.
pub fn clone_pending_remote(
    _input: &PendingRemote<dyn CacheStorageSideDataWriter>,
) -> Option<PendingRemote<dyn CacheStorageSideDataWriter>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_maps_to_default_both_ways() {
        assert_eq!(
            to_mojom(CacheStorageSideDataWriterTag::kDefault),
            Wire::kDefault
        );
        assert_eq!(
            from_mojom(Wire::kDefault),
            Some(CacheStorageSideDataWriterTag::kDefault)
        );
    }

    #[test]
    fn clone_gives_an_empty_remote() {
        let (remote, _receiver) = chromium_mojom::bindings::pipe::<dyn CacheStorageSideDataWriter>(
            &chromium_base::task::TaskQueue::default(),
        );
        assert!(clone_pending_remote(&remote).is_none());
    }
}
