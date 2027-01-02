// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/user_agent/user_agent_metadata.h`
//! and `third_party/blink/common/user_agent/user_agent_metadata.cc`.
//!
//! The strings of [`UserAgentMetadata`] are `String`. [`UserAgentMetadata::demarshal`]
//! returns `None` when a stored string is not UTF-8, where the C++ accepts any
//! bytes. Nothing is replaced.

use chromium_base::feature::{Feature, FeatureList};
use chromium_base::pickle::{Pickle, PickleIterator};
use net_http_s1::structured_headers::{
    serialize_list, BareItem, List, ParameterizedItem, ParameterizedMember,
};

/// The feature `features::kUACHOverrideBlank`. Disabled by default.
pub const UACH_OVERRIDE_BLANK: Feature = Feature {
    name: "UACHOverrideBlank",
    enabled_by_default: false,
};

/// Values for the Sec-CH-UA-Form-Factors header.
/// <https://wicg.github.io/ua-client-hints/#sec-ch-ua-form-factors>
pub const DESKTOP_FORM_FACTOR: &str = "Desktop";
pub const AUTOMOTIVE_FORM_FACTOR: &str = "Automotive";
pub const MOBILE_FORM_FACTOR: &str = "Mobile";
pub const TABLET_FORM_FACTOR: &str = "Tablet";
pub const XR_FORM_FACTOR: &str = "XR";
pub const E_INK_FORM_FACTOR: &str = "EInk";
pub const WATCH_FORM_FACTOR: &str = "Watch";

/// The form factors that [`UserAgentMetadata::is_valid_form_factor`] accepts.
const VALID_FORM_FACTORS: [&str; 7] = [
    DESKTOP_FORM_FACTOR,
    AUTOMOTIVE_FORM_FACTOR,
    MOBILE_FORM_FACTOR,
    TABLET_FORM_FACTOR,
    XR_FORM_FACTOR,
    E_INK_FORM_FACTOR,
    WATCH_FORM_FACTOR,
];

/// The version of the pickled format of [`UserAgentMetadata::marshal`].
const VERSION: u32 = 3;

/// A brand and its version.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UserAgentBrandVersion {
    pub brand: String,
    /// Either the "full version" or the "major version". For brands it is the
    /// major version of each brand. For the full version list it is the full
    /// version of each brand.
    pub version: String,
}

impl UserAgentBrandVersion {
    pub fn new(ua_brand: String, ua_version: String) -> Self {
        Self {
            brand: ua_brand,
            version: ua_version,
        }
    }
}

/// A list of brands and versions.
pub type UserAgentBrandList = Vec<UserAgentBrandVersion>;

/// The user agent client hints of a page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UserAgentMetadata {
    pub brand_version_list: UserAgentBrandList,
    pub brand_full_version_list: UserAgentBrandList,
    pub full_version: String,
    pub platform: String,
    pub platform_version: String,
    pub architecture: String,
    pub model: String,
    pub mobile: bool,
    pub bitness: String,
    pub wow64: bool,
    /// The form factors. The embedder must make sure that they follow the W3C
    /// draft: <https://wicg.github.io/ua-client-hints/#sec-ch-ua-form-factors>.
    pub form_factors: Vec<String>,
}

/// Returns the structured header of a brand list. The version is a parameter
/// `v` when it is not empty.
fn serialize_brand_version_list(ua_brand_version_list: &UserAgentBrandList) -> String {
    let brand_version_header: List = ua_brand_version_list
        .iter()
        .map(|brand_version| {
            let params = if brand_version.version.is_empty() {
                Vec::new()
            } else {
                vec![(
                    "v".to_owned(),
                    BareItem::String(brand_version.version.clone()),
                )]
            };
            ParameterizedMember::Item(ParameterizedItem {
                item: BareItem::String(brand_version.brand.clone()),
                params,
            })
        })
        .collect();
    serialize_list(&brand_version_header).unwrap_or_default()
}

/// The `checked_cast<uint32_t>` of a length. Like the C++ CHECK, it panics when
/// the value does not fit.
fn checked_u32(len: usize) -> u32 {
    match u32::try_from(len) {
        Ok(value) => value,
        Err(_) => panic!("length does not fit in 32 bits"),
    }
}

/// Writes the brand and version pairs of a list.
fn write_brand_list(out: &mut Pickle, list: &UserAgentBrandList) {
    out.write_u32(checked_u32(list.len()));
    for brand_version in list {
        out.write_string(brand_version.brand.as_bytes());
        out.write_string(brand_version.version.as_bytes());
    }
}

/// Reads a brand list. Returns `None` on the first failed read. The count is
/// not used to reserve memory: the loop ends when the data ends.
fn read_brand_list(input: &mut PickleIterator<'_>) -> Option<UserAgentBrandList> {
    let size = input.read_u32()?;
    let mut list = Vec::new();
    for _ in 0..size {
        let brand = read_utf8(input)?;
        let version = read_utf8(input)?;
        list.push(UserAgentBrandVersion::new(brand, version));
    }
    Some(list)
}

/// Reads a string of the pickle, which must be UTF-8.
fn read_utf8(input: &mut PickleIterator<'_>) -> Option<String> {
    String::from_utf8(input.read_string()?.to_vec()).ok()
}

impl UserAgentMetadata {
    /// The full version list as a structured header.
    pub fn serialize_brand_full_version_list(&self) -> String {
        serialize_brand_version_list(&self.brand_full_version_list)
    }

    /// The major version list as a structured header.
    pub fn serialize_brand_major_version_list(&self) -> String {
        serialize_brand_version_list(&self.brand_version_list)
    }

    /// The form factors as a structured header.
    pub fn serialize_form_factors(&self) -> String {
        let structured: List = self
            .form_factors
            .iter()
            .map(|form_factor| {
                ParameterizedMember::Item(ParameterizedItem {
                    item: BareItem::String(form_factor.clone()),
                    params: Vec::new(),
                })
            })
            .collect();
        serialize_list(&structured).unwrap_or_default()
    }

    /// Encodes `metadata` as a pickle. `None` gives `None`. Panics if a length
    /// does not fit in 32 bits.
    pub fn marshal(metadata: Option<&UserAgentMetadata>) -> Option<Vec<u8>> {
        let in_ = metadata?;
        let mut out = Pickle::new();
        out.write_u32(VERSION);
        write_brand_list(&mut out, &in_.brand_version_list);
        write_brand_list(&mut out, &in_.brand_full_version_list);
        out.write_string(in_.full_version.as_bytes());
        out.write_string(in_.platform.as_bytes());
        out.write_string(in_.platform_version.as_bytes());
        out.write_string(in_.architecture.as_bytes());
        out.write_string(in_.model.as_bytes());
        out.write_bool(in_.mobile);
        out.write_string(in_.bitness.as_bytes());
        out.write_bool(in_.wow64);
        out.write_u32(checked_u32(in_.form_factors.len()));
        for form_factor in &in_.form_factors {
            out.write_string(form_factor.as_bytes());
        }
        Some(out.as_bytes())
    }

    /// Decodes a pickle made by [`UserAgentMetadata::marshal`]. Returns `None`
    /// for `None`, for another version, for truncated data, and for a string
    /// that is not UTF-8.
    pub fn demarshal(encoded: Option<&[u8]>) -> Option<UserAgentMetadata> {
        let encoded = encoded?;
        let mut in_ = PickleIterator::with_data(encoded);
        if in_.read_u32()? != VERSION {
            return None;
        }
        let mut out = UserAgentMetadata {
            brand_version_list: read_brand_list(&mut in_)?,
            brand_full_version_list: read_brand_list(&mut in_)?,
            ..Default::default()
        };
        out.full_version = read_utf8(&mut in_)?;
        out.platform = read_utf8(&mut in_)?;
        out.platform_version = read_utf8(&mut in_)?;
        out.architecture = read_utf8(&mut in_)?;
        out.model = read_utf8(&mut in_)?;
        out.mobile = in_.read_bool()?;
        out.bitness = read_utf8(&mut in_)?;
        out.wow64 = in_.read_bool()?;
        let form_factors_size = in_.read_u32()?;
        for _ in 0..form_factors_size {
            out.form_factors.push(read_utf8(&mut in_)?);
        }
        Some(out)
    }

    /// Returns true if `form_factor` is one of the valid form factors.
    pub fn is_valid_form_factor(form_factor: &str) -> bool {
        VALID_FORM_FACTORS.contains(&form_factor)
    }
}

/// Overrides the user agent and the client hints of a navigation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UserAgentOverride {
    /// An empty string means no override. Then `ua_metadata_override` must be
    /// `None` too.
    pub ua_string_override: String,
    /// `Some` if custom values for the client hints should be used. If this is
    /// `None` and `ua_string_override` is not empty, no client hints are sent.
    pub ua_metadata_override: Option<UserAgentMetadata>,
}

impl UserAgentOverride {
    /// Sets only the user agent, with blank client hints when the feature
    /// `UACHOverrideBlank` is enabled in `features`.
    pub fn user_agent_only(ua: &str, features: &FeatureList) -> Self {
        let mut result = UserAgentOverride {
            ua_string_override: ua.to_owned(),
            ua_metadata_override: None,
        };
        // If the user agent is not empty, the system default is assumed to be
        // used for the client hints.
        if !ua.is_empty() && features.is_enabled(&UACH_OVERRIDE_BLANK) {
            result.ua_metadata_override = Some(UserAgentMetadata::default());
        }
        result
    }
}

/// The traits of `third_party/blink/common/user_agent/user_agent_mojom_traits.cc`:
/// the conversions between these types and the generated mojom types of
/// `chromium-mojom`. The wire encoding of the Mojo messages is not part of this
/// crate, so a round trip here is a conversion to the mojom type and back.
/// Every mojom string is UTF-8 text, so the conversions cannot fail.
pub mod mojom_traits {
    use super::{UserAgentBrandVersion, UserAgentMetadata, UserAgentOverride};
    use chromium_mojom::third_party::blink::public::mojom::user_agent::user_agent_metadata as mojom;

    /// `StructTraits<UserAgentBrandVersionDataView, UserAgentBrandVersion>`.
    pub fn brand_version_to_mojom(value: &UserAgentBrandVersion) -> mojom::UserAgentBrandVersion {
        mojom::UserAgentBrandVersion {
            brand: value.brand.clone(),
            version: value.version.clone(),
        }
    }

    /// `StructTraits<UserAgentBrandVersionDataView, UserAgentBrandVersion>::Read`.
    pub fn brand_version_from_mojom(value: &mojom::UserAgentBrandVersion) -> UserAgentBrandVersion {
        UserAgentBrandVersion {
            brand: value.brand.clone(),
            version: value.version.clone(),
        }
    }

    /// `StructTraits<UserAgentMetadataDataView, UserAgentMetadata>`, in the
    /// field order of the mojom struct.
    pub fn metadata_to_mojom(value: &UserAgentMetadata) -> mojom::UserAgentMetadata {
        mojom::UserAgentMetadata {
            brand_version_list: value
                .brand_version_list
                .iter()
                .map(brand_version_to_mojom)
                .collect(),
            brand_full_version_list: value
                .brand_full_version_list
                .iter()
                .map(brand_version_to_mojom)
                .collect(),
            full_version: value.full_version.clone(),
            platform: value.platform.clone(),
            platform_version: value.platform_version.clone(),
            architecture: value.architecture.clone(),
            model: value.model.clone(),
            mobile: value.mobile,
            bitness: value.bitness.clone(),
            wow64: value.wow64,
            form_factors: value.form_factors.clone(),
        }
    }

    /// `StructTraits<UserAgentMetadataDataView, UserAgentMetadata>::Read`.
    pub fn metadata_from_mojom(value: &mojom::UserAgentMetadata) -> UserAgentMetadata {
        UserAgentMetadata {
            brand_version_list: value
                .brand_version_list
                .iter()
                .map(brand_version_from_mojom)
                .collect(),
            brand_full_version_list: value
                .brand_full_version_list
                .iter()
                .map(brand_version_from_mojom)
                .collect(),
            full_version: value.full_version.clone(),
            platform: value.platform.clone(),
            platform_version: value.platform_version.clone(),
            architecture: value.architecture.clone(),
            model: value.model.clone(),
            mobile: value.mobile,
            bitness: value.bitness.clone(),
            wow64: value.wow64,
            form_factors: value.form_factors.clone(),
        }
    }

    /// `StructTraits<UserAgentOverrideDataView, UserAgentOverride>`.
    pub fn override_to_mojom(value: &UserAgentOverride) -> mojom::UserAgentOverride {
        mojom::UserAgentOverride {
            ua_string_override: value.ua_string_override.clone(),
            ua_metadata_override: value.ua_metadata_override.as_ref().map(metadata_to_mojom),
        }
    }

    /// `StructTraits<UserAgentOverrideDataView, UserAgentOverride>::Read`.
    pub fn override_from_mojom(value: &mojom::UserAgentOverride) -> UserAgentOverride {
        UserAgentOverride {
            ua_string_override: value.ua_string_override.clone(),
            ua_metadata_override: value.ua_metadata_override.as_ref().map(metadata_from_mojom),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> UserAgentMetadata {
        UserAgentMetadata {
            brand_version_list: vec![UserAgentBrandVersion::new("Chromium".into(), "120".into())],
            brand_full_version_list: vec![UserAgentBrandVersion::new(
                "Chromium".into(),
                "120.0.6099.0".into(),
            )],
            full_version: "120.0.6099.0".into(),
            platform: "Linux".into(),
            platform_version: "6.5".into(),
            architecture: "x86".into(),
            model: String::new(),
            mobile: true,
            bitness: "64".into(),
            wow64: false,
            form_factors: vec![MOBILE_FORM_FACTOR.into()],
        }
    }

    #[test]
    fn marshal_round_trip() {
        let metadata = sample();
        let encoded = UserAgentMetadata::marshal(Some(&metadata));
        assert_eq!(
            UserAgentMetadata::demarshal(encoded.as_deref()),
            Some(metadata)
        );
    }

    #[test]
    fn marshal_none_is_none() {
        assert_eq!(UserAgentMetadata::marshal(None), None);
        assert_eq!(UserAgentMetadata::demarshal(None), None);
    }

    #[test]
    fn demarshal_rejects_other_version_and_truncation() {
        let encoded = UserAgentMetadata::marshal(Some(&sample())).expect("encoded");
        let mut other = encoded.clone();
        other[0] = 4;
        assert_eq!(UserAgentMetadata::demarshal(Some(&other)), None);
        for len in 0..encoded.len() {
            assert_eq!(
                UserAgentMetadata::demarshal(Some(&encoded[..len])),
                None,
                "length {len}"
            );
        }
    }

    #[test]
    fn serialize_brand_lists() {
        let metadata = sample();
        assert_eq!(
            metadata.serialize_brand_major_version_list(),
            "\"Chromium\";v=\"120\""
        );
        assert_eq!(
            metadata.serialize_brand_full_version_list(),
            "\"Chromium\";v=\"120.0.6099.0\""
        );
        assert_eq!(metadata.serialize_form_factors(), "\"Mobile\"");
        assert_eq!(UserAgentMetadata::default().serialize_form_factors(), "");
    }

    #[test]
    fn valid_form_factors() {
        assert!(UserAgentMetadata::is_valid_form_factor("EInk"));
        assert!(!UserAgentMetadata::is_valid_form_factor("eink"));
        assert!(!UserAgentMetadata::is_valid_form_factor(""));
    }

    #[test]
    fn user_agent_only_blank_hints_when_enabled() {
        let mut features = FeatureList::default();
        let off = UserAgentOverride::user_agent_only("Mozilla", &features);
        assert_eq!(off.ua_metadata_override, None);
        features.set_enabled(&UACH_OVERRIDE_BLANK, true);
        let on = UserAgentOverride::user_agent_only("Mozilla", &features);
        assert_eq!(on.ua_metadata_override, Some(UserAgentMetadata::default()));
        let empty = UserAgentOverride::user_agent_only("", &features);
        assert_eq!(empty.ua_metadata_override, None);
    }

    /// The values of `MakeToEncode()` in `user_agent_metadata_unittest.cc`.
    fn make_to_encode() -> UserAgentMetadata {
        let brand = |brand: &str, version: &str| {
            UserAgentBrandVersion::new(brand.to_owned(), version.to_owned())
        };
        UserAgentMetadata {
            brand_version_list: vec![brand("a", "3"), brand("b", "5")],
            brand_full_version_list: vec![brand("a", "3.14"), brand("b", "5.03")],
            full_version: "3.14".into(),
            platform: "TR-DOS".into(),
            platform_version: "5.03".into(),
            architecture: "Z80".into(),
            model: "unofficial".into(),
            mobile: false,
            bitness: "8".into(),
            wow64: true,
            form_factors: vec!["tubular".into()],
        }
    }

    fn round_trip(metadata: &UserAgentMetadata) -> Option<UserAgentMetadata> {
        UserAgentMetadata::demarshal(UserAgentMetadata::marshal(Some(metadata)).as_deref())
    }

    #[test]
    fn boundary() {
        assert_eq!(UserAgentMetadata::marshal(None), None);
        assert_eq!(UserAgentMetadata::demarshal(None), None);
        assert_eq!(UserAgentMetadata::demarshal(Some(b"nonsense")), None);
    }

    #[test]
    fn basic() {
        let to_encode = make_to_encode();
        assert_eq!(round_trip(&to_encode), Some(to_encode));
    }

    #[test]
    fn mobile() {
        let mut to_encode = make_to_encode();
        to_encode.mobile = true;
        assert_eq!(round_trip(&to_encode), Some(to_encode));
    }

    #[test]
    fn empty_form_factors() {
        let mut to_encode = make_to_encode();
        to_encode.form_factors = Vec::new();
        assert_eq!(round_trip(&to_encode), Some(to_encode));
    }

    #[test]
    fn multi_form_factors() {
        let mut to_encode = make_to_encode();
        to_encode.form_factors = vec!["a".into(), "b".into()];
        assert_eq!(round_trip(&to_encode), Some(to_encode));
    }

    /// `UserAgentMetaDataTest.MojoTraits`, as a conversion to the mojom type and
    /// back.
    #[test]
    fn mojo_traits() {
        let mut to_encode = make_to_encode();
        let copied =
            mojom_traits::metadata_from_mojom(&mojom_traits::metadata_to_mojom(&to_encode));
        assert_eq!(to_encode, copied);

        to_encode.mobile = true;
        let copied =
            mojom_traits::metadata_from_mojom(&mojom_traits::metadata_to_mojom(&to_encode));
        assert_eq!(to_encode, copied);
    }

    #[test]
    fn serialize_form_factors_cases() {
        let mut uam = UserAgentMetadata {
            form_factors: Vec::new(),
            ..Default::default()
        };
        assert_eq!(uam.serialize_form_factors(), "");
        uam.form_factors = vec!["Desktop".into()];
        assert_eq!(uam.serialize_form_factors(), "\"Desktop\"");
        uam.form_factors = vec!["Desktop".into(), "Tablet".into()];
        assert_eq!(uam.serialize_form_factors(), "\"Desktop\", \"Tablet\"");
    }
}
