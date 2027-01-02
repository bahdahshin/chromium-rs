// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/viz/public/cpp/compositing/resource_id_mojom_traits.h` and `.cc`:
//! the struct conversion of `viz::ResourceId`. IDs in the range that viz
//! reserves for itself are rejected when read from a message.

use chromium_mojom::services::viz::public::mojom::compositing::resource_id as mojom;
use components_viz_s2::resource_id::{ResourceId, K_VIZ_RESERVED_RANGE_START_ID};

/// `StructTraits<ResourceIdDataView, ResourceId>::value`.
///
/// # Panics
///
/// In debug builds, panics when the ID is in the range reserved for viz, as
/// the C++ `DCHECK_LT` does.
pub fn resource_id_value(id: &ResourceId) -> u32 {
    debug_assert!(
        id.get_unsafe_value() < K_VIZ_RESERVED_RANGE_START_ID.get_unsafe_value(),
        "resource id is in the range reserved for viz"
    );
    id.get_unsafe_value()
}

/// `StructTraits<ResourceIdDataView, ResourceId>::Read`: returns `None` for an
/// ID at or above the start of the reserved range.
pub fn read_resource_id(data: &mojom::ResourceId) -> Option<ResourceId> {
    let result = ResourceId::new(data.value);
    if result.get_unsafe_value() >= K_VIZ_RESERVED_RANGE_START_ID.get_unsafe_value() {
        return None;
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserved_ids_are_rejected() {
        let start = K_VIZ_RESERVED_RANGE_START_ID.get_unsafe_value();
        assert!(read_resource_id(&mojom::ResourceId { value: start }).is_none());
        assert!(read_resource_id(&mojom::ResourceId { value: u32::MAX }).is_none());
        let last = read_resource_id(&mojom::ResourceId { value: start - 1 });
        assert_eq!(last.map(|id| id.get_unsafe_value()), Some(start - 1));
    }
}
