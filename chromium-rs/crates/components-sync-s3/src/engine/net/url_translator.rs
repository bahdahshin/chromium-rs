// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/net/url_translator.h` and `.cc`.
//!
//! The client name is "Chromium", which is the name that a build without
//! Google Chrome branding uses. A Google Chrome build would use "Google Chrome".

use net_base_s1::url_util::append_query_parameter;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

const PARAMETER_CLIENT: &str = "client";
const PARAMETER_CLIENT_ID: &str = "client_id";
const CLIENT_NAME: &str = "Chromium";

/// `AppendSyncQueryString`: `base` with the `client` and `client_id` query
/// parameters added. `deps` supplies the URL functions that the query code
/// needs.
pub fn append_sync_query_string<D: UrlFunctions>(deps: &D, base: &GURL, client_id: &str) -> GURL {
    let result = append_query_parameter(deps, base, PARAMETER_CLIENT, CLIENT_NAME);
    append_query_parameter(deps, &result, PARAMETER_CLIENT_ID, client_id)
}
