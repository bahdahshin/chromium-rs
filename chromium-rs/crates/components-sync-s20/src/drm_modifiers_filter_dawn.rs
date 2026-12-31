// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/command_buffer/service/drm_modifiers_filter_dawn.{h,cc}`.

use std::collections::BTreeMap;

use components_viz_s1::shared_image_format::SharedImageFormat;
use gpu_command_buffer_s13::shared_image_format_service_utils::{to_dawn_format, wgpu};
use gpu_command_buffer_s14::drm_util_linux::{
    get_four_cc_format_from_shared_image_format, DRM_SHARED_IMAGE_FORMATS,
};

use crate::drm_modifiers_filter::DrmModifiersFilter;

/// `DRM_FORMAT_INVALID` of `drm_fourcc.h`.
const DRM_FORMAT_INVALID: u32 = 0;

/// `DRM_FORMAT_MOD_VENDOR_INTEL` of `drm_fourcc.h`.
const DRM_FORMAT_MOD_VENDOR_INTEL: u64 = 0x01;

/// `fourcc_mod_code(vendor, val)` of `drm_fourcc.h`.
const fn fourcc_mod_code(vendor: u64, val: u64) -> u64 {
    (vendor << 56) | (val & 0x00ff_ffff_ffff_ffff)
}

const I915_FORMAT_MOD_Y_TILED_CCS: u64 = fourcc_mod_code(DRM_FORMAT_MOD_VENDOR_INTEL, 4);
const I915_FORMAT_MOD_YF_TILED_CCS: u64 = fourcc_mod_code(DRM_FORMAT_MOD_VENDOR_INTEL, 5);
const I915_FORMAT_MOD_Y_TILED_GEN12_RC_CCS: u64 = fourcc_mod_code(DRM_FORMAT_MOD_VENDOR_INTEL, 6);
const I915_FORMAT_MOD_Y_TILED_GEN12_MC_CCS: u64 = fourcc_mod_code(DRM_FORMAT_MOD_VENDOR_INTEL, 7);
const I915_FORMAT_MOD_Y_TILED_GEN12_RC_CCS_CC: u64 =
    fourcc_mod_code(DRM_FORMAT_MOD_VENDOR_INTEL, 8);
const I915_FORMAT_MOD_4_TILED_DG2_RC_CCS: u64 = fourcc_mod_code(DRM_FORMAT_MOD_VENDOR_INTEL, 10);
const I915_FORMAT_MOD_4_TILED_DG2_MC_CCS: u64 = fourcc_mod_code(DRM_FORMAT_MOD_VENDOR_INTEL, 11);
const I915_FORMAT_MOD_4_TILED_DG2_RC_CCS_CC: u64 = fourcc_mod_code(DRM_FORMAT_MOD_VENDOR_INTEL, 12);

/// `kModifierBlocklist`: all the multiple-memory-plane modifiers, because Dawn
/// does not yet support multiple memory plane formats.
const MODIFIER_BLOCKLIST: [u64; 8] = [
    I915_FORMAT_MOD_Y_TILED_CCS,
    I915_FORMAT_MOD_YF_TILED_CCS,
    I915_FORMAT_MOD_Y_TILED_GEN12_RC_CCS,
    I915_FORMAT_MOD_Y_TILED_GEN12_MC_CCS,
    I915_FORMAT_MOD_Y_TILED_GEN12_RC_CCS_CC,
    I915_FORMAT_MOD_4_TILED_DG2_RC_CCS,
    I915_FORMAT_MOD_4_TILED_DG2_MC_CCS,
    I915_FORMAT_MOD_4_TILED_DG2_RC_CCS_CC,
];

/// The calls that the filter makes on `wgpu::Adapter`. The adapter is in no
/// crate of the tree.
pub trait DawnAdapter {
    /// `GetFormatCapabilities(format, &formatCapabilities)` with a
    /// `wgpu::DawnDrmFormatCapabilities` in the chain. Returns the modifier of
    /// each property, in order. The list is empty when the chain has no
    /// properties or a count of zero.
    fn get_format_drm_modifiers(&self, format: wgpu::TextureFormat) -> Vec<u64>;
}

/// Removes the modifiers of `kModifierBlocklist`, keeping the order.
fn remove_blocklisted(modifiers: Vec<u64>) -> Vec<u64> {
    modifiers
        .into_iter()
        .filter(|modifier| !MODIFIER_BLOCKLIST.contains(modifier))
        .collect()
}

/// `GetDawnModifierMap`: the modifiers that Dawn can import for each format of
/// `kDrmSharedImageFormats`, without the blocklisted ones.
fn get_dawn_modifier_map(adapter: &dyn DawnAdapter) -> BTreeMap<SharedImageFormat, Vec<u64>> {
    let mut modifier_map = BTreeMap::new();
    for si_format in DRM_SHARED_IMAGE_FORMATS {
        let wgpu_format = to_dawn_format(si_format);
        if wgpu_format == wgpu::TextureFormat::Undefined {
            modifier_map.entry(si_format).or_insert_with(Vec::new);
            continue;
        }
        let modifiers = remove_blocklisted(adapter.get_format_drm_modifiers(wgpu_format));
        modifier_map.entry(si_format).or_insert(modifiers);
    }
    modifier_map
}

/// `PopulateDawnDrmFormatsAndModifiers`: adds to `fourcc_modifier_map` the
/// modifiers that Dawn supports for each fourcc format. An entry that is
/// already in the map is kept.
pub fn populate_dawn_drm_formats_and_modifiers(
    adapter: &dyn DawnAdapter,
    fourcc_modifier_map: &mut BTreeMap<u32, Vec<u64>>,
) {
    let buffer_format_map = get_dawn_modifier_map(adapter);
    for (format, modifiers) in buffer_format_map {
        let fourcc_format = get_four_cc_format_from_shared_image_format(&format);
        if fourcc_format == DRM_FORMAT_INVALID {
            continue;
        }
        fourcc_modifier_map
            .entry(fourcc_format)
            .or_insert(modifiers);
    }
}

/// `DrmModifiersFilterDawn`: lets clients filter out the modifiers that Dawn
/// cannot import.
pub struct DrmModifiersFilterDawn {
    /// Map from all SharedImageFormats to the modifiers supported by that
    /// format.
    modifier_map: BTreeMap<SharedImageFormat, Vec<u64>>,
    /// The `HasEquivalentBufferFormat` check of `viz/common/resources`, which
    /// the filter `CHECK`s. The function is in a header that is not in the tree.
    has_equivalent_buffer_format: fn(SharedImageFormat) -> bool,
}

impl DrmModifiersFilterDawn {
    /// `DrmModifiersFilterDawn(wgpu::Adapter adapter)`.
    pub fn new(
        adapter: &dyn DawnAdapter,
        has_equivalent_buffer_format: fn(SharedImageFormat) -> bool,
    ) -> Self {
        Self {
            modifier_map: get_dawn_modifier_map(adapter),
            has_equivalent_buffer_format,
        }
    }
}

impl DrmModifiersFilter for DrmModifiersFilterDawn {
    /// `Filter`.
    ///
    /// # Panics
    ///
    /// Panics if `format` has no equivalent buffer format, as the C++ `CHECK`
    /// does, or if the format is not in the map, as `flat_map::at` does.
    fn filter(&self, format: SharedImageFormat, modifiers: &[u64]) -> Vec<u64> {
        assert!((self.has_equivalent_buffer_format)(format));
        let Some(modifier_set) = self.modifier_map.get(&format) else {
            panic!("DrmModifiersFilterDawn: format is not in the map");
        };
        modifiers
            .iter()
            .copied()
            .filter(|modifier| modifier_set.contains(modifier))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use components_viz_s1::shared_image_format::SinglePlaneFormat;

    use super::*;

    fn always_equivalent(_format: SharedImageFormat) -> bool {
        true
    }

    /// A filter with the given map. The map is built from its parts, because
    /// [`DrmModifiersFilterDawn::new`] asks Dawn for every DRM format, and
    /// `ToDawnFormat` asserts for the formats that Dawn does not have.
    fn filter_with_map(format: SharedImageFormat, modifiers: Vec<u64>) -> DrmModifiersFilterDawn {
        let mut modifier_map = BTreeMap::new();
        modifier_map.insert(format, modifiers);
        DrmModifiersFilterDawn {
            modifier_map,
            has_equivalent_buffer_format: always_equivalent,
        }
    }

    #[test]
    fn blocklisted_modifiers_are_removed() {
        let modifiers = vec![
            0,
            I915_FORMAT_MOD_Y_TILED_CCS,
            7,
            I915_FORMAT_MOD_4_TILED_DG2_RC_CCS_CC,
        ];
        assert_eq!(remove_blocklisted(modifiers), vec![0, 7]);
    }

    #[test]
    fn filter_keeps_only_supported_modifiers_in_input_order() {
        let filter = filter_with_map(SinglePlaneFormat::BGRA_8888, vec![5, 6]);
        assert_eq!(
            filter.filter(SinglePlaneFormat::BGRA_8888, &[6, 1, 5, 6]),
            vec![6, 5, 6]
        );
    }

    #[test]
    fn filter_of_empty_list_is_empty() {
        let filter = filter_with_map(SinglePlaneFormat::RGBA_8888, vec![0, 7]);
        assert!(filter.filter(SinglePlaneFormat::RGBA_8888, &[]).is_empty());
    }

    #[test]
    fn modifier_codes_match_drm_fourcc() {
        assert_eq!(I915_FORMAT_MOD_Y_TILED_CCS, 0x0100_0000_0000_0004);
        assert_eq!(I915_FORMAT_MOD_YF_TILED_CCS, 0x0100_0000_0000_0005);
        assert_eq!(I915_FORMAT_MOD_4_TILED_DG2_RC_CCS_CC, 0x0100_0000_0000_000c);
    }
}
