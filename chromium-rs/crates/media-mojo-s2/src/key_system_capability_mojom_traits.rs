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

use media_base_s12::cdm_capability::CdmCapability;
use media_base_s14::key_system_capability::KeySystemCapability;

use crate::cdm_capability_mojom_traits::{
    mojom::{CdmCapabilityDataView, CdmCapabilityQueryStatus as MojomCdmCapabilityQueryStatus},
    CdmCapabilityQueryStatusEnumTraits, CdmCapabilityStructTraits,
};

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

    // `Read` is not ported. Its checks are on the sides, but it returns the
    // `CdmCapability` of each side, and `CdmCapability` cannot be read (see the
    // crate documentation).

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
}
