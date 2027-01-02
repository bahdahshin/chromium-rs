// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `mojo::EnumTraits<ntp::most_relevant_tab_resumption::mojom::FormFactor,
//! syncer::DeviceInfo::FormFactor>`, from
//! `chrome/browser/new_tab_page/modules/v2/most_relevant_tab_resumption/url_visit_types_mojom_traits.h`.
//!
//! The generated enum `FormFactor` of `url_visit_types.mojom` is not in
//! `chromium-mojom`, so it is written here with the values of the `.mojom`
//! file. The `DeviceInfo` form factor comes from `components-sync-device-info-s1`.

use components_sync_device_info_s1::device_info::FormFactor as DeviceInfoFormFactor;

/// `ntp::most_relevant_tab_resumption::mojom::FormFactor`, from
/// `url_visit_types.mojom`. The values are those of the `.mojom` file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum FormFactor {
    Unknown = 0,
    Desktop = 1,
    Phone = 2,
    Tablet = 3,
    Automotive = 4,
    Wearable = 5,
    Tv = 6,
}

/// `EnumTraits::ToMojom`: the mojom form of a `DeviceInfo` form factor.
pub fn to_mojom(input: DeviceInfoFormFactor) -> FormFactor {
    match input {
        DeviceInfoFormFactor::Unknown => FormFactor::Unknown,
        DeviceInfoFormFactor::Desktop => FormFactor::Desktop,
        DeviceInfoFormFactor::Phone => FormFactor::Phone,
        DeviceInfoFormFactor::Tablet => FormFactor::Tablet,
        DeviceInfoFormFactor::Automotive => FormFactor::Automotive,
        DeviceInfoFormFactor::Wearable => FormFactor::Wearable,
        DeviceInfoFormFactor::Tv => FormFactor::Tv,
    }
}

/// `EnumTraits::FromMojom`: the `DeviceInfo` form factor of a mojom value.
pub fn from_mojom(input: FormFactor) -> DeviceInfoFormFactor {
    match input {
        FormFactor::Unknown => DeviceInfoFormFactor::Unknown,
        FormFactor::Desktop => DeviceInfoFormFactor::Desktop,
        FormFactor::Phone => DeviceInfoFormFactor::Phone,
        FormFactor::Tablet => DeviceInfoFormFactor::Tablet,
        FormFactor::Automotive => DeviceInfoFormFactor::Automotive,
        FormFactor::Wearable => DeviceInfoFormFactor::Wearable,
        FormFactor::Tv => DeviceInfoFormFactor::Tv,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_DEVICE_INFO: [DeviceInfoFormFactor; 7] = [
        DeviceInfoFormFactor::Unknown,
        DeviceInfoFormFactor::Desktop,
        DeviceInfoFormFactor::Phone,
        DeviceInfoFormFactor::Tablet,
        DeviceInfoFormFactor::Automotive,
        DeviceInfoFormFactor::Wearable,
        DeviceInfoFormFactor::Tv,
    ];

    #[test]
    fn mojom_values_match_the_mojom_file() {
        assert_eq!(FormFactor::Unknown as i32, 0);
        assert_eq!(FormFactor::Desktop as i32, 1);
        assert_eq!(FormFactor::Phone as i32, 2);
        assert_eq!(FormFactor::Tablet as i32, 3);
        assert_eq!(FormFactor::Automotive as i32, 4);
        assert_eq!(FormFactor::Wearable as i32, 5);
        assert_eq!(FormFactor::Tv as i32, 6);
    }

    #[test]
    fn to_mojom_maps_each_form_factor_to_the_same_name() {
        assert_eq!(to_mojom(DeviceInfoFormFactor::Unknown), FormFactor::Unknown);
        assert_eq!(to_mojom(DeviceInfoFormFactor::Desktop), FormFactor::Desktop);
        assert_eq!(to_mojom(DeviceInfoFormFactor::Phone), FormFactor::Phone);
        assert_eq!(to_mojom(DeviceInfoFormFactor::Tablet), FormFactor::Tablet);
        assert_eq!(
            to_mojom(DeviceInfoFormFactor::Automotive),
            FormFactor::Automotive
        );
        assert_eq!(
            to_mojom(DeviceInfoFormFactor::Wearable),
            FormFactor::Wearable
        );
        assert_eq!(to_mojom(DeviceInfoFormFactor::Tv), FormFactor::Tv);
    }

    #[test]
    fn round_trip_keeps_every_form_factor() {
        for value in ALL_DEVICE_INFO {
            assert_eq!(from_mojom(to_mojom(value)), value);
        }
    }

    #[test]
    fn from_mojom_maps_each_mojom_value_back() {
        let all_mojom = [
            FormFactor::Unknown,
            FormFactor::Desktop,
            FormFactor::Phone,
            FormFactor::Tablet,
            FormFactor::Automotive,
            FormFactor::Wearable,
            FormFactor::Tv,
        ];
        for value in all_mojom {
            assert_eq!(to_mojom(from_mojom(value)), value);
        }
        assert_eq!(from_mojom(FormFactor::Tv), DeviceInfoFormFactor::Tv);
    }
}
