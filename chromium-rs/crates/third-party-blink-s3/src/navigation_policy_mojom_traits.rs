// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/navigation/navigation_policy_mojom_traits.cc`:
//! the struct traits of `blink::NavigationDownloadPolicy` and its bitset of
//! download types.
//!
//! The mojom struct is `chromium_mojom`'s `NavigationDownloadPolicy`. Its
//! fields are not nullable in Rust, so the C++ `Read` calls that fail on a
//! null struct cannot fail here, and the readers return `true`.

use chromium_mojom::third_party::blink::public::mojom::navigation::navigation_policy as wire;

use crate::navigation_policy::{
    NavigationDownloadPolicy, NavigationDownloadType as Type, NavigationDownloadTypes,
};

/// `CreateDownloadTypes`: the mojom struct of a bitset of download types.
pub fn create_download_types(types: &NavigationDownloadTypes) -> wire::NavigationDownloadTypes {
    wire::NavigationDownloadTypes {
        view_source: download_types_view_source(types),
        opener_cross_origin: download_types_opener_cross_origin(types),
        ad_frame_no_gesture: download_types_ad_frame_no_gesture(types),
        ad_frame: download_types_ad_frame(types),
        sandbox: download_types_sandbox(types),
        no_gesture: download_types_no_gesture(types),
        ad_script: download_types_ad_script(types),
    }
}

/// `StructTraits<DownloadTypesDataView, DownloadTypes>::view_source`.
pub fn download_types_view_source(types: &NavigationDownloadTypes) -> bool {
    types.test(Type::ViewSource)
}

/// `StructTraits<DownloadTypesDataView, DownloadTypes>::opener_cross_origin`.
pub fn download_types_opener_cross_origin(types: &NavigationDownloadTypes) -> bool {
    types.test(Type::OpenerCrossOrigin)
}

/// `StructTraits<DownloadTypesDataView, DownloadTypes>::ad_frame_no_gesture`.
pub fn download_types_ad_frame_no_gesture(types: &NavigationDownloadTypes) -> bool {
    types.test(Type::AdFrameNoGesture)
}

/// `StructTraits<DownloadTypesDataView, DownloadTypes>::ad_frame`.
pub fn download_types_ad_frame(types: &NavigationDownloadTypes) -> bool {
    types.test(Type::AdFrame)
}

/// `StructTraits<DownloadTypesDataView, DownloadTypes>::sandbox`.
pub fn download_types_sandbox(types: &NavigationDownloadTypes) -> bool {
    types.test(Type::Sandbox)
}

/// `StructTraits<DownloadTypesDataView, DownloadTypes>::no_gesture`.
pub fn download_types_no_gesture(types: &NavigationDownloadTypes) -> bool {
    types.test(Type::NoGesture)
}

/// `StructTraits<DownloadTypesDataView, DownloadTypes>::ad_script`.
pub fn download_types_ad_script(types: &NavigationDownloadTypes) -> bool {
    types.test(Type::AdScript)
}

/// `StructTraits<DownloadTypesDataView, DownloadTypes>::Read`. The bits that
/// the mojom struct sets are added to `out`, and the other bits are kept.
pub fn download_types_read(
    input: &wire::NavigationDownloadTypes,
    out: &mut NavigationDownloadTypes,
) -> bool {
    let flags = [
        (input.view_source, Type::ViewSource),
        (input.opener_cross_origin, Type::OpenerCrossOrigin),
        (input.ad_frame_no_gesture, Type::AdFrameNoGesture),
        (input.ad_frame, Type::AdFrame),
        (input.sandbox, Type::Sandbox),
        (input.no_gesture, Type::NoGesture),
        (input.ad_script, Type::AdScript),
    ];
    for (set, download_type) in flags {
        if set {
            out.set(download_type);
        }
    }
    true
}

/// `StructTraits<NavigationDownloadPolicyDataView, NavigationDownloadPolicy>::observed_types`.
pub fn observed_types(download_policy: &NavigationDownloadPolicy) -> wire::NavigationDownloadTypes {
    create_download_types(&download_policy.observed_types)
}

/// `StructTraits<NavigationDownloadPolicyDataView, NavigationDownloadPolicy>::disallowed_types`.
pub fn disallowed_types(
    download_policy: &NavigationDownloadPolicy,
) -> wire::NavigationDownloadTypes {
    create_download_types(&download_policy.disallowed_types)
}

/// `StructTraits<NavigationDownloadPolicyDataView, NavigationDownloadPolicy>::Read`.
pub fn download_policy_read(
    input: &wire::NavigationDownloadPolicy,
    out: &mut NavigationDownloadPolicy,
) -> bool {
    download_types_read(&input.observed_types, &mut out.observed_types)
        && download_types_read(&input.disallowed_types, &mut out.disallowed_types)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn download_types_round_trip() {
        let mut types = NavigationDownloadTypes::default();
        types.set(Type::Sandbox);
        types.set(Type::AdScript);
        let mojom = create_download_types(&types);
        assert!(mojom.sandbox && mojom.ad_script);
        assert!(!mojom.view_source && !mojom.ad_frame);
        let mut back = NavigationDownloadTypes::default();
        assert!(download_types_read(&mojom, &mut back));
        assert_eq!(types, back);
    }

    #[test]
    fn read_keeps_existing_bits() {
        let mut out = NavigationDownloadTypes::default();
        out.set(Type::ViewSource);
        let input = wire::NavigationDownloadTypes {
            no_gesture: true,
            ..Default::default()
        };
        assert!(download_types_read(&input, &mut out));
        assert!(out.test(Type::ViewSource) && out.test(Type::NoGesture));
        assert!(!out.test(Type::AdFrame));
    }

    #[test]
    fn policy_round_trip() {
        let mut policy = NavigationDownloadPolicy::default();
        policy.observed_types.set(Type::AdFrame);
        policy.disallowed_types.set(Type::OpenerCrossOrigin);
        let mojom = wire::NavigationDownloadPolicy {
            observed_types: observed_types(&policy),
            disallowed_types: disallowed_types(&policy),
        };
        let mut back = NavigationDownloadPolicy::default();
        assert!(download_policy_read(&mojom, &mut back));
        assert_eq!(policy, back);
    }
}
