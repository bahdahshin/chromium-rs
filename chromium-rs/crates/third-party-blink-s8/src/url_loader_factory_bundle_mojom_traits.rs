// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/loader/url_loader_factory_bundle_mojom_traits.cc`:
//! how a `blink::PendingURLLoaderFactoryBundle` is sent and read as the
//! `blink::mojom::URLLoaderFactoryBundle` struct.
//!
//! The C++ `StructTraits` takes the fields out of the bundle with `std::move`.
//! Here each getter takes the field out of the bundle with `Option::take` or
//! `std::mem::take`, which leaves the same empty value behind. The data view
//! is the [`URLLoaderFactoryBundleFields`] struct, since the generated data
//! view is not in `chromium-mojom`.

use third_party_blink_s3::url_loader_factory_bundle::{
    OriginMap, PendingFactory, PendingURLLoaderFactoryBundle, SchemeMap,
};

/// The fields of `blink::mojom::URLLoaderFactoryBundle`, as the reads of
/// `StructTraits::Read` give them.
pub struct URLLoaderFactoryBundleFields<L> {
    /// `default_factory`: a null pending remote is `None`.
    pub default_factory: Option<PendingFactory>,
    /// `scheme_specific_factories`.
    pub scheme_specific_factories: SchemeMap,
    /// `isolated_world_factories`.
    pub isolated_world_factories: OriginMap,
    /// `bypass_redirect_checks`.
    pub bypass_redirect_checks: bool,
    /// `local_resource_loader_config`: a null pointer is `None`.
    pub local_resource_loader_config: Option<L>,
}

/// `default_factory(BundleInfoType& bundle)`: takes the default factory out.
pub fn default_factory<L>(bundle: &mut PendingURLLoaderFactoryBundle<L>) -> Option<PendingFactory> {
    bundle.pending_default_factory().take()
}

/// `scheme_specific_factories(BundleInfoType& bundle)`: takes the map out.
pub fn scheme_specific_factories<L>(bundle: &mut PendingURLLoaderFactoryBundle<L>) -> SchemeMap {
    std::mem::take(bundle.pending_scheme_specific_factories())
}

/// `isolated_world_factories(BundleInfoType& bundle)`: takes the map out.
/// The key `Origin` has interior mutability, as in `third-party-blink-s3`.
#[allow(clippy::mutable_key_type)]
pub fn isolated_world_factories<L>(bundle: &mut PendingURLLoaderFactoryBundle<L>) -> OriginMap {
    std::mem::take(bundle.pending_isolated_world_factories())
}

/// `bypass_redirect_checks(BundleInfoType& bundle)`.
pub fn bypass_redirect_checks<L>(bundle: &PendingURLLoaderFactoryBundle<L>) -> bool {
    bundle.bypass_redirect_checks()
}

/// `local_resource_loader_config(BundleInfoType& bundle)`: takes the config out.
pub fn local_resource_loader_config<L>(bundle: &mut PendingURLLoaderFactoryBundle<L>) -> Option<L> {
    bundle.local_resource_loader_config().take()
}

/// `StructTraits<blink::mojom::URLLoaderFactoryBundleDataView, ...>::Read`:
/// the bundle that the fields describe. Every read of the data view succeeds
/// on typed fields, so the read cannot fail.
pub fn read_bundle<L>(data: URLLoaderFactoryBundleFields<L>) -> PendingURLLoaderFactoryBundle<L> {
    PendingURLLoaderFactoryBundle::new(
        data.default_factory,
        data.scheme_specific_factories,
        data.isolated_world_factories,
        data.local_resource_loader_config,
        data.bypass_redirect_checks,
    )
}
