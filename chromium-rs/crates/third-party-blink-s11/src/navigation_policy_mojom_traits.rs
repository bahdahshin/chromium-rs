// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/navigation/navigation_policy_mojom_traits.h`.
//!
//! The `.cc` of this header is `third_party/blink/common/navigation/navigation_policy_mojom_traits.cc`,
//! which `third-party-blink-s3` ports. The functions here are the `StructTraits`
//! members of the header, and each one forwards to that port, so that the
//! members exist in this crate under the names of the header.

use chromium_mojom::third_party::blink::public::mojom::navigation::navigation_policy as wire;
use third_party_blink_s3::navigation_policy::{NavigationDownloadPolicy, NavigationDownloadTypes};
use third_party_blink_s3::navigation_policy_mojom_traits as traits;

/// `StructTraits::view_source`.
pub fn view_source(types: &NavigationDownloadTypes) -> bool {
    traits::download_types_view_source(types)
}

/// `StructTraits::opener_cross_origin`.
pub fn opener_cross_origin(types: &NavigationDownloadTypes) -> bool {
    traits::download_types_opener_cross_origin(types)
}

/// `StructTraits::ad_frame_no_gesture`.
pub fn ad_frame_no_gesture(types: &NavigationDownloadTypes) -> bool {
    traits::download_types_ad_frame_no_gesture(types)
}

/// `StructTraits::ad_frame`.
pub fn ad_frame(types: &NavigationDownloadTypes) -> bool {
    traits::download_types_ad_frame(types)
}

/// `StructTraits::sandbox`.
pub fn sandbox(types: &NavigationDownloadTypes) -> bool {
    traits::download_types_sandbox(types)
}

/// `StructTraits::no_gesture`.
pub fn no_gesture(types: &NavigationDownloadTypes) -> bool {
    traits::download_types_no_gesture(types)
}

/// `StructTraits::ad_script`.
pub fn ad_script(types: &NavigationDownloadTypes) -> bool {
    traits::download_types_ad_script(types)
}

/// `StructTraits::Read`.
pub fn read(input: &wire::NavigationDownloadTypes, out: &mut NavigationDownloadTypes) -> bool {
    traits::download_types_read(input, out)
}

/// `StructTraits<NavigationDownloadPolicyDataView, NavigationDownloadPolicy>::observed_types`.
pub fn observed_types(download_policy: &NavigationDownloadPolicy) -> wire::NavigationDownloadTypes {
    traits::observed_types(download_policy)
}

/// `StructTraits<NavigationDownloadPolicyDataView, NavigationDownloadPolicy>::disallowed_types`.
pub fn disallowed_types(
    download_policy: &NavigationDownloadPolicy,
) -> wire::NavigationDownloadTypes {
    traits::disallowed_types(download_policy)
}

/// `StructTraits<NavigationDownloadPolicyDataView, NavigationDownloadPolicy>::Read`.
pub fn read_policy(
    input: &wire::NavigationDownloadPolicy,
    out: &mut NavigationDownloadPolicy,
) -> bool {
    traits::download_policy_read(input, out)
}
