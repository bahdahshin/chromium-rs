// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the inline part of `net/device_bound_sessions/session_inclusion_rules.h`.
//!
//! The class has more methods and a list of URL rules. Those are defined in
//! `session_inclusion_rules.cc`, which is not in this crate, so the URL rules
//! are not here either.

use net_base_s1::schemeful_site::SchemefulSite;
use url_s3::origin::Origin;

/// `SessionInclusionRules`: which requests may be deferred on account of a
/// session. Only the fields that the accessors below read are here.
#[derive(Clone, Debug)]
pub struct SessionInclusionRules {
    /// `origin_`: the origin that created or set the session.
    origin: Origin,
    /// `may_include_site_`: whether the origin is allowed to include its whole
    /// site.
    may_include_site: bool,
    /// `include_site_`: the site of `origin`, if the session includes the whole
    /// site.
    include_site: Option<SchemefulSite>,
}

impl SessionInclusionRules {
    /// Makes the rules from their fields. The C++ constructors that compute
    /// them are in `session_inclusion_rules.cc`, which is not in this crate, so
    /// the caller must have computed the fields the way that file does.
    pub fn from_fields(
        origin: Origin,
        may_include_site: bool,
        include_site: Option<SchemefulSite>,
    ) -> Self {
        Self {
            origin,
            may_include_site,
            include_site,
        }
    }

    /// `may_include_site_for_testing()`.
    pub fn may_include_site_for_testing(&self) -> bool {
        self.may_include_site
    }

    /// `origin()`.
    pub fn origin(&self) -> &Origin {
        &self.origin
    }

    /// `includes_site()`.
    pub fn includes_site(&self) -> bool {
        self.include_site.is_some()
    }
}
