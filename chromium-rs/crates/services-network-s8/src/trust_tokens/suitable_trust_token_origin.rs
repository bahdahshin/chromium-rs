// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/trust_tokens/suitable_trust_token_origin.{h,cc}`.
//!
//! `SuitableTrustTokenOrigin` is a `url::Origin` that is known to be HTTP or
//! HTTPS and potentially trustworthy. The C++ calls
//! `network::IsOriginPotentiallyTrustworthy`, which is defined in
//! `net/base/is_potentially_trustworthy.cc`. No slice ports that file, so the
//! call is the [`IsOriginPotentiallyTrustworthy`] trait, which the caller
//! supplies.

use std::ops::Deref;

use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

/// `network::IsOriginPotentiallyTrustworthy` (`net/base/is_potentially_trustworthy.h`).
/// Not ported: see the module documentation.
pub trait IsOriginPotentiallyTrustworthy {
    /// Returns whether `origin` is potentially trustworthy, including any
    /// allowlisting of the caller.
    fn is_origin_potentially_trustworthy(&self, origin: &Origin) -> bool;
}

/// `network::SuitableTrustTokenOrigin`: a thin wrapper over `url::Origin`
/// that enforces the invariants of Trust Tokens persistent state keys. The
/// origin is HTTP or HTTPS, and potentially trustworthy.
///
/// The C++ implicit conversion to `const url::Origin&` is the [`Deref`]
/// implementation here.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SuitableTrustTokenOrigin {
    origin: Origin,
}

impl SuitableTrustTokenOrigin {
    /// `SuitableTrustTokenOrigin::Create(url::Origin)`. Returns `None` if
    /// `origin` is not HTTP or HTTPS, or is not potentially trustworthy.
    /// Otherwise wraps `origin`.
    pub fn create<T: IsOriginPotentiallyTrustworthy>(
        trust: &T,
        origin: Origin,
    ) -> Option<SuitableTrustTokenOrigin> {
        if origin.scheme() != b"https" && origin.scheme() != b"http" {
            return None;
        }
        if !trust.is_origin_potentially_trustworthy(&origin) {
            return None;
        }
        Some(SuitableTrustTokenOrigin { origin })
    }

    /// `SuitableTrustTokenOrigin::Create(const GURL&)`. Creates the origin of
    /// `url` with `url_deps`, then calls [`Self::create`].
    pub fn create_from_url<U: UrlFunctions, T: IsOriginPotentiallyTrustworthy>(
        url_deps: &U,
        trust: &T,
        url: &GURL,
    ) -> Option<SuitableTrustTokenOrigin> {
        Self::create(trust, Origin::create(url_deps, url))
    }

    /// `SuitableTrustTokenOrigin::Serialize`. Returns the serialization of the
    /// origin. The bytes are those of `url::Origin::Serialize`.
    pub fn serialize(&self) -> Vec<u8> {
        self.origin.serialize()
    }

    /// `SuitableTrustTokenOrigin::origin`.
    pub fn origin(&self) -> &Origin {
        &self.origin
    }
}

impl Deref for SuitableTrustTokenOrigin {
    type Target = Origin;

    /// The widening conversion `operator const url::Origin&`.
    fn deref(&self) -> &Origin {
        &self.origin
    }
}
