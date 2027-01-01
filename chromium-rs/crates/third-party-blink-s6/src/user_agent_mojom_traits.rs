// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/user_agent/user_agent_mojom_traits.h`
//! and `third_party/blink/common/user_agent/user_agent_mojom_traits.cc`.
//!
//! The `StructTraits` getters of the C++ header are the fields of the domain
//! types in `third_party_blink_s4::user_agent_metadata`. Here they are the
//! functions below, because those types are in another crate. The `Read`
//! functions copy the generated message into the domain type. Every string in
//! the message is already UTF-8 in Rust, so the copy cannot fail.

use chromium_mojom::third_party::blink::public::mojom::user_agent::user_agent_metadata as wire;
use third_party_blink_s4::user_agent_metadata::{
    UserAgentBrandList, UserAgentBrandVersion, UserAgentMetadata, UserAgentOverride,
};

/// `StructTraits<UserAgentBrandVersionDataView>::brand`.
pub fn brand(data: &UserAgentBrandVersion) -> &str {
    &data.brand
}

/// `StructTraits<UserAgentBrandVersionDataView>::version`.
pub fn version(data: &UserAgentBrandVersion) -> &str {
    &data.version
}

/// `StructTraits<UserAgentMetadataDataView>::brand_version_list`.
pub fn brand_version_list(data: &UserAgentMetadata) -> &UserAgentBrandList {
    &data.brand_version_list
}

/// `StructTraits<UserAgentMetadataDataView>::brand_full_version_list`.
pub fn brand_full_version_list(data: &UserAgentMetadata) -> &UserAgentBrandList {
    &data.brand_full_version_list
}

/// `StructTraits<UserAgentMetadataDataView>::full_version`.
pub fn full_version(data: &UserAgentMetadata) -> &str {
    &data.full_version
}

/// `StructTraits<UserAgentMetadataDataView>::platform`.
pub fn platform(data: &UserAgentMetadata) -> &str {
    &data.platform
}

/// `StructTraits<UserAgentMetadataDataView>::platform_version`.
pub fn platform_version(data: &UserAgentMetadata) -> &str {
    &data.platform_version
}

/// `StructTraits<UserAgentMetadataDataView>::architecture`.
pub fn architecture(data: &UserAgentMetadata) -> &str {
    &data.architecture
}

/// `StructTraits<UserAgentMetadataDataView>::model`.
pub fn model(data: &UserAgentMetadata) -> &str {
    &data.model
}

/// `StructTraits<UserAgentMetadataDataView>::mobile`.
pub fn mobile(data: &UserAgentMetadata) -> bool {
    data.mobile
}

/// `StructTraits<UserAgentMetadataDataView>::bitness`.
pub fn bitness(data: &UserAgentMetadata) -> &str {
    &data.bitness
}

/// `StructTraits<UserAgentMetadataDataView>::wow64`.
pub fn wow64(data: &UserAgentMetadata) -> bool {
    data.wow64
}

/// `StructTraits<UserAgentMetadataDataView>::form_factors`.
pub fn form_factors(data: &UserAgentMetadata) -> &[String] {
    &data.form_factors
}

/// `StructTraits<UserAgentOverrideDataView>::ua_string_override`.
pub fn ua_string_override(data: &UserAgentOverride) -> &str {
    &data.ua_string_override
}

/// `StructTraits<UserAgentOverrideDataView>::ua_metadata_override`.
pub fn ua_metadata_override(data: &UserAgentOverride) -> Option<&UserAgentMetadata> {
    data.ua_metadata_override.as_ref()
}

/// `StructTraits<UserAgentBrandVersionDataView, UserAgentBrandVersion>::Read`.
pub fn user_agent_brand_version_read(data: wire::UserAgentBrandVersion) -> UserAgentBrandVersion {
    UserAgentBrandVersion {
        brand: data.brand,
        version: data.version,
    }
}

/// `StructTraits<UserAgentMetadataDataView, UserAgentMetadata>::Read`.
pub fn user_agent_metadata_read(data: wire::UserAgentMetadata) -> UserAgentMetadata {
    UserAgentMetadata {
        brand_version_list: data
            .brand_version_list
            .into_iter()
            .map(user_agent_brand_version_read)
            .collect(),
        brand_full_version_list: data
            .brand_full_version_list
            .into_iter()
            .map(user_agent_brand_version_read)
            .collect(),
        full_version: data.full_version,
        platform: data.platform,
        platform_version: data.platform_version,
        architecture: data.architecture,
        model: data.model,
        mobile: data.mobile,
        bitness: data.bitness,
        wow64: data.wow64,
        form_factors: data.form_factors,
    }
}

/// `StructTraits<UserAgentOverrideDataView, UserAgentOverride>::Read`.
pub fn user_agent_override_read(data: wire::UserAgentOverride) -> UserAgentOverride {
    UserAgentOverride {
        ua_string_override: data.ua_string_override,
        ua_metadata_override: data.ua_metadata_override.map(user_agent_metadata_read),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brand_version(brand: &str, version: &str) -> wire::UserAgentBrandVersion {
        wire::UserAgentBrandVersion {
            brand: brand.to_string(),
            version: version.to_string(),
        }
    }

    #[test]
    fn brand_version_is_copied() {
        let read = user_agent_brand_version_read(brand_version("Chromium", "120"));
        assert_eq!(brand(&read), "Chromium");
        assert_eq!(version(&read), "120");
    }

    #[test]
    fn metadata_is_copied_field_by_field() {
        let message = wire::UserAgentMetadata {
            brand_version_list: vec![brand_version("A", "1"), brand_version("B", "2")],
            brand_full_version_list: vec![brand_version("A", "1.0.0.0")],
            full_version: "1.0.0.0".to_string(),
            platform: "Linux".to_string(),
            platform_version: "6.1".to_string(),
            architecture: "x86".to_string(),
            model: String::new(),
            mobile: true,
            bitness: "64".to_string(),
            wow64: false,
            form_factors: vec!["Desktop".to_string()],
        };
        let read = user_agent_metadata_read(message);
        assert_eq!(read.brand_version_list.len(), 2);
        assert_eq!(brand(&read.brand_version_list[1]), "B");
        assert_eq!(brand_full_version_list(&read).len(), 1);
        assert_eq!(full_version(&read), "1.0.0.0");
        assert_eq!(platform(&read), "Linux");
        assert_eq!(platform_version(&read), "6.1");
        assert_eq!(architecture(&read), "x86");
        assert_eq!(model(&read), "");
        assert!(mobile(&read));
        assert_eq!(bitness(&read), "64");
        assert!(!wow64(&read));
        assert_eq!(form_factors(&read), ["Desktop".to_string()]);
    }

    #[test]
    fn override_keeps_the_optional_metadata() {
        let without = user_agent_override_read(wire::UserAgentOverride {
            ua_string_override: "Custom".to_string(),
            ua_metadata_override: None,
        });
        assert_eq!(ua_string_override(&without), "Custom");
        assert!(ua_metadata_override(&without).is_none());

        let with = user_agent_override_read(wire::UserAgentOverride {
            ua_string_override: String::new(),
            ua_metadata_override: Some(wire::UserAgentMetadata::default()),
        });
        assert_eq!(ua_string_override(&with), "");
        assert!(ua_metadata_override(&with).is_some());
    }
}
