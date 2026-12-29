// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/device_bound_sessions/session_key.h`.

use net_base_s1::schemeful_site::SchemefulSite;

/// `SessionKey::Id`: the server-issued identifier of a session, a
/// `base::StrongAlias` over `std::string`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id(pub String);

/// `net::device_bound_sessions::SessionKey`: the unique identifier of a
/// `Session`. The derived `Hash` is the C++ `AbslHashValue`, which combines
/// the site and the id in that order.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionKey {
    pub site: SchemefulSite,
    pub id: Id,
}
