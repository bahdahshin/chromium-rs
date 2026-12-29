// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Constants used for the URLMatcher component of the Declarative API.
//! Port of `components/url_matcher/url_matcher_constants.h`.

/// Keys of dictionaries for URL constraints.
pub const PORTS_KEY: &str = "ports";
pub const SCHEMES_KEY: &str = "schemes";
pub const HOST_CONTAINS_KEY: &str = "hostContains";
pub const HOST_EQUALS_KEY: &str = "hostEquals";
pub const HOST_PREFIX_KEY: &str = "hostPrefix";
pub const HOST_SUFFIX_KEY: &str = "hostSuffix";
pub const HOST_SUFFIX_PATH_PREFIX_KEY: &str = "hostSuffixPathPrefix";
pub const ORIGIN_AND_PATH_MATCHES_KEY: &str = "originAndPathMatches";
pub const PATH_CONTAINS_KEY: &str = "pathContains";
pub const PATH_EQUALS_KEY: &str = "pathEquals";
pub const PATH_PREFIX_KEY: &str = "pathPrefix";
pub const PATH_SUFFIX_KEY: &str = "pathSuffix";
pub const QUERY_CONTAINS_KEY: &str = "queryContains";
pub const QUERY_EQUALS_KEY: &str = "queryEquals";
pub const QUERY_PREFIX_KEY: &str = "queryPrefix";
pub const QUERY_SUFFIX_KEY: &str = "querySuffix";
pub const URL_CONTAINS_KEY: &str = "urlContains";
pub const URL_EQUALS_KEY: &str = "urlEquals";
pub const URL_MATCHES_KEY: &str = "urlMatches";
pub const URL_PREFIX_KEY: &str = "urlPrefix";
pub const URL_SUFFIX_KEY: &str = "urlSuffix";
pub const CIDR_BLOCKS_KEY: &str = "cidrBlocks";
