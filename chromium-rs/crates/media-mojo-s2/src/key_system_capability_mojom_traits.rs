// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/mojo/mojom/key_system_capability_mojom_traits.h` and `.cc`.
//!
//! The C++ traits convert `media::KeySystemCapability` to and from the mojom
//! struct `KeySystemCapability` of `key_system_support.mojom`. A capability
//! is either a `CdmCapability` or a query status, for the software and the
//! hardware secure side. The data view holds the optional fields that the
//! generated reader gives to `Read`. The wire encoding of mojo is not ported.

use media_base_s12::cdm_capability::{CdmCapability, CdmCapabilityOrStatus};
use media_base_s14::key_system_capability::KeySystemCapability;

use crate::cdm_capability_mojom_traits::{
    mojom::{CdmCapabilityDataView, CdmCapabilityQueryStatus as MojomCdmCapabilityQueryStatus},
    CdmCapabilityQueryStatusEnumTraits, CdmCapabilityStructTraits,
};

/// One side of the `Read` of `KeySystemCapability`: the capability when it is
/// set, or the query status when it is. When both or neither are set, the side
/// does not read.
fn read_side(
    capability: Option<&CdmCapabilityDataView>,
    status: Option<MojomCdmCapabilityQueryStatus>,
) -> Option<CdmCapabilityOrStatus> {
    match (capability, status) {
        (Some(data), None) => CdmCapabilityStructTraits::read(data).map(Ok),
        (None, Some(status)) => Some(Err(CdmCapabilityQueryStatusEnumTraits::from_mojom(status))),
        _ => None,
    }
}

/// The data view of `media.mojom.KeySystemCapability`.
pub mod mojom {
    use super::*;

    /// `media.mojom.KeySystemCapability`: for each side, one of the capability
    /// and the query status is set.
    #[derive(Clone, Debug, PartialEq)]
    pub struct KeySystemCapabilityDataView {
        pub sw_secure_capability: Option<CdmCapabilityDataView>,
        pub hw_secure_capability: Option<CdmCapabilityDataView>,
        pub sw_secure_capability_query_status: Option<MojomCdmCapabilityQueryStatus>,
        pub hw_secure_capability_query_status: Option<MojomCdmCapabilityQueryStatus>,
    }
}

use mojom::KeySystemCapabilityDataView;

/// `StructTraits<KeySystemCapabilityDataView, KeySystemCapability>`.
pub struct KeySystemCapabilityStructTraits;

impl KeySystemCapabilityStructTraits {
    /// The software secure capability, or `None` when the result is a status.
    pub fn sw_secure_capability(input: &KeySystemCapability) -> Option<&CdmCapability> {
        input.sw_cdm_capability_or_status.as_ref().ok()
    }

    /// The hardware secure capability, or `None` when the result is a status.
    pub fn hw_secure_capability(input: &KeySystemCapability) -> Option<&CdmCapability> {
        input.hw_cdm_capability_or_status.as_ref().ok()
    }

    /// The software query status, or `None` when the result is a capability.
    pub fn sw_secure_capability_query_status(
        input: &KeySystemCapability,
    ) -> Option<MojomCdmCapabilityQueryStatus> {
        input
            .sw_cdm_capability_or_status
            .as_ref()
            .err()
            .map(|status| CdmCapabilityQueryStatusEnumTraits::to_mojom(*status))
    }

    /// The hardware query status, or `None` when the result is a capability.
    pub fn hw_secure_capability_query_status(
        input: &KeySystemCapability,
    ) -> Option<MojomCdmCapabilityQueryStatus> {
        input
            .hw_cdm_capability_or_status
            .as_ref()
            .err()
            .map(|status| CdmCapabilityQueryStatusEnumTraits::to_mojom(*status))
    }

    /// `Read`: builds the capability of each side. On each side exactly one of
    /// the capability and the query status must be set: when both or neither
    /// are, the read fails.
    pub fn read(input: &KeySystemCapabilityDataView) -> Option<KeySystemCapability> {
        let sw = read_side(
            input.sw_secure_capability.as_ref(),
            input.sw_secure_capability_query_status,
        )?;
        let hw = read_side(
            input.hw_secure_capability.as_ref(),
            input.hw_secure_capability_query_status,
        )?;
        Some(KeySystemCapability::new(sw, hw))
    }

    /// The data view that the writer of the mojom struct sends for `input`.
    pub fn to_data_view(input: &KeySystemCapability) -> KeySystemCapabilityDataView {
        KeySystemCapabilityDataView {
            sw_secure_capability: Self::sw_secure_capability(input)
                .map(CdmCapabilityStructTraits::to_data_view),
            hw_secure_capability: Self::hw_secure_capability(input)
                .map(CdmCapabilityStructTraits::to_data_view),
            sw_secure_capability_query_status: Self::sw_secure_capability_query_status(input),
            hw_secure_capability_query_status: Self::hw_secure_capability_query_status(input),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use media_base_s12::cdm_capability::{CdmCapabilityQueryStatus, Version, VideoCodecInfo};
    use media_base_s2::audio_codecs::AudioCodec;
    use media_base_s3::video_codecs::VideoCodec;
    use media_base_s3::video_codecs::VideoCodecProfile;
    use std::collections::BTreeMap;
    use std::collections::BTreeSet;

    #[test]
    fn a_status_side_is_written_as_a_status() {
        let input = KeySystemCapability {
            sw_cdm_capability_or_status: Err(CdmCapabilityQueryStatus::Pending),
            hw_cdm_capability_or_status: Err(CdmCapabilityQueryStatus::NoMediaDrmSupport),
        };
        let data = KeySystemCapabilityStructTraits::to_data_view(&input);
        assert_eq!(data.sw_secure_capability, None);
        assert_eq!(data.hw_secure_capability, None);
        assert_eq!(
            data.sw_secure_capability_query_status,
            Some(MojomCdmCapabilityQueryStatus::kPending)
        );
        assert_eq!(
            data.hw_secure_capability_query_status,
            Some(MojomCdmCapabilityQueryStatus::kNoMediaDrmSupport)
        );
    }

    #[test]
    fn a_capability_side_is_written_as_a_capability() {
        let capability = CdmCapability::new(
            BTreeSet::from([AudioCodec::Opus]),
            BTreeMap::from([(
                VideoCodec::VP9,
                VideoCodecInfo::new(BTreeSet::from([VideoCodecProfile::Vp9Profile0])),
            )]),
            BTreeSet::new(),
            BTreeSet::new(),
            Version::new(vec![1, 0, 0, 0]),
        );
        let input = KeySystemCapability {
            sw_cdm_capability_or_status: Ok(capability.clone()),
            hw_cdm_capability_or_status: Err(CdmCapabilityQueryStatus::UnsupportedKeySystem),
        };
        let data = KeySystemCapabilityStructTraits::to_data_view(&input);
        assert_eq!(
            data.sw_secure_capability,
            Some(CdmCapabilityStructTraits::to_data_view(&capability))
        );
        assert_eq!(data.sw_secure_capability_query_status, None);
        assert_eq!(
            data.hw_secure_capability_query_status,
            Some(MojomCdmCapabilityQueryStatus::kUnsupportedKeySystem)
        );
    }

    fn sample_capability() -> CdmCapability {
        CdmCapability::new(
            BTreeSet::from([AudioCodec::Opus]),
            BTreeMap::from([(
                VideoCodec::VP9,
                VideoCodecInfo::new(BTreeSet::from([VideoCodecProfile::Vp9Profile0])),
            )]),
            BTreeSet::new(),
            BTreeSet::new(),
            Version::new(vec![1, 0, 0, 0]),
        )
    }

    #[test]
    fn round_trip_with_a_capability_and_a_status() {
        let input = KeySystemCapability {
            sw_cdm_capability_or_status: Ok(sample_capability()),
            hw_cdm_capability_or_status: Err(CdmCapabilityQueryStatus::NoMediaDrmSupport),
        };
        let data = KeySystemCapabilityStructTraits::to_data_view(&input);
        let output = KeySystemCapabilityStructTraits::read(&data).expect("read");
        assert_eq!(output, input);
        let sw = output.sw_cdm_capability_or_status.expect("capability");
        assert_eq!(sw.version, Version::new(vec![1, 0, 0, 0]));
    }

    #[test]
    fn round_trip_with_two_statuses() {
        let input = KeySystemCapability {
            sw_cdm_capability_or_status: Err(CdmCapabilityQueryStatus::Pending),
            hw_cdm_capability_or_status: Err(CdmCapabilityQueryStatus::NoMediaDrmSupport),
        };
        let data = KeySystemCapabilityStructTraits::to_data_view(&input);
        let output = KeySystemCapabilityStructTraits::read(&data).expect("read");
        assert_eq!(output, input);
    }

    #[test]
    fn a_side_with_both_a_capability_and_a_status_does_not_read() {
        let mut data = KeySystemCapabilityStructTraits::to_data_view(&KeySystemCapability {
            sw_cdm_capability_or_status: Ok(sample_capability()),
            hw_cdm_capability_or_status: Err(CdmCapabilityQueryStatus::Unknown),
        });
        data.sw_secure_capability_query_status = Some(MojomCdmCapabilityQueryStatus::kUnknown);
        assert_eq!(KeySystemCapabilityStructTraits::read(&data), None);
    }

    #[test]
    fn a_side_with_neither_a_capability_nor_a_status_does_not_read() {
        let mut data = KeySystemCapabilityStructTraits::to_data_view(&KeySystemCapability {
            sw_cdm_capability_or_status: Err(CdmCapabilityQueryStatus::Unknown),
            hw_cdm_capability_or_status: Err(CdmCapabilityQueryStatus::Unknown),
        });
        data.sw_secure_capability_query_status = None;
        assert_eq!(KeySystemCapabilityStructTraits::read(&data), None);
    }

    #[test]
    fn the_hardware_side_is_checked_too() {
        let mut data = KeySystemCapabilityStructTraits::to_data_view(&KeySystemCapability {
            sw_cdm_capability_or_status: Err(CdmCapabilityQueryStatus::Unknown),
            hw_cdm_capability_or_status: Err(CdmCapabilityQueryStatus::Unknown),
        });
        data.hw_secure_capability_query_status = None;
        assert_eq!(KeySystemCapabilityStructTraits::read(&data), None);

        // Only the capability is set: the hardware side reads.
        data.hw_secure_capability =
            Some(CdmCapabilityStructTraits::to_data_view(&sample_capability()));
        let output = KeySystemCapabilityStructTraits::read(&data).expect("read");
        assert_eq!(output.hw_cdm_capability_or_status, Ok(sample_capability()));

        // Both are set: the hardware side does not read.
        data.hw_secure_capability_query_status = Some(MojomCdmCapabilityQueryStatus::kUnknown);
        assert_eq!(KeySystemCapabilityStructTraits::read(&data), None);
    }
}
