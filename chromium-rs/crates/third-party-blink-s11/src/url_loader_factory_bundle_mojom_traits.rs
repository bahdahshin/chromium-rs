// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/loader/url_loader_factory_bundle_mojom_traits.h`.
//!
//! The `.cc` of this header is `third_party/blink/common/loader/url_loader_factory_bundle_mojom_traits.cc`,
//! which `third-party-blink-s8` ports. The functions here are the `StructTraits`
//! members of the header, and each one forwards to that port. The null bundle
//! is `None`, so `IsNull` and `SetToNull` are the `Option` checks.

use third_party_blink_s3::url_loader_factory_bundle::{
    OriginMap, PendingFactory, PendingURLLoaderFactoryBundle, SchemeMap,
};
use third_party_blink_s8::url_loader_factory_bundle_mojom_traits as traits;
use traits::URLLoaderFactoryBundleFields;

/// `StructTraits::IsNull`.
pub fn is_null<L>(bundle: &Option<PendingURLLoaderFactoryBundle<L>>) -> bool {
    bundle.is_none()
}

/// `StructTraits::SetToNull`.
pub fn set_to_null<L>(bundle: &mut Option<PendingURLLoaderFactoryBundle<L>>) {
    *bundle = None;
}

/// `StructTraits::default_factory`.
pub fn default_factory<L>(bundle: &mut PendingURLLoaderFactoryBundle<L>) -> Option<PendingFactory> {
    traits::default_factory(bundle)
}

/// `StructTraits::scheme_specific_factories`.
pub fn scheme_specific_factories<L>(bundle: &mut PendingURLLoaderFactoryBundle<L>) -> SchemeMap {
    traits::scheme_specific_factories(bundle)
}

/// `StructTraits::isolated_world_factories`.
///
/// The key type `Origin` has interior mutability for its cached tuple, which
/// is not changed by the map, so the lint about mutable keys does not apply.
#[allow(clippy::mutable_key_type)]
pub fn isolated_world_factories<L>(bundle: &mut PendingURLLoaderFactoryBundle<L>) -> OriginMap {
    traits::isolated_world_factories(bundle)
}

/// `StructTraits::bypass_redirect_checks`.
pub fn bypass_redirect_checks<L>(bundle: &PendingURLLoaderFactoryBundle<L>) -> bool {
    traits::bypass_redirect_checks(bundle)
}

/// `StructTraits::local_resource_loader_config`.
pub fn local_resource_loader_config<L>(bundle: &mut PendingURLLoaderFactoryBundle<L>) -> Option<L> {
    traits::local_resource_loader_config(bundle)
}

/// `StructTraits::Read`.
pub fn read<L>(data: URLLoaderFactoryBundleFields<L>) -> PendingURLLoaderFactoryBundle<L> {
    traits::read_bundle(data)
}
