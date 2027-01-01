// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of content/browser/site_shard.h and site_shard.cc.

use std::fmt;

/// Sites that don't require a dedicated process are split into "shards".
/// Sites in different shards never share a renderer process.
///
/// Shards only apply to processes that are not locked to a site. Sites that
/// require a dedicated process are always in the default shard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SiteShard {
    /// The shard containing all sites that are not in the embedder shard.
    Default,
    /// The shard containing the sites passed to
    /// `BrowserContext::SetSitesForEmbedderShard()`.
    EmbedderSites,
}

impl SiteShard {
    /// The last value, as `kMaxValue` in C++.
    pub const MAX_VALUE: SiteShard = SiteShard::EmbedderSites;
}

/// The number of shards, as `kSiteShardCount` in C++.
pub const SITE_SHARD_COUNT: usize = SiteShard::MAX_VALUE as usize + 1;

/// Returns a human-readable name for `shard`, for logging and debugging.
pub fn site_shard_to_string(shard: SiteShard) -> &'static str {
    match shard {
        SiteShard::Default => "default",
        SiteShard::EmbedderSites => "embedder-sites",
    }
}

impl fmt::Display for SiteShard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(site_shard_to_string(*self))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn site_shard_count_covers_all_values() {
        assert_eq!(SITE_SHARD_COUNT, 2);
        assert_eq!(SiteShard::MAX_VALUE as usize, 1);
        assert_eq!(SiteShard::Default as usize, 0);
    }

    #[test]
    fn to_string_names() {
        assert_eq!(site_shard_to_string(SiteShard::Default), "default");
        assert_eq!(
            site_shard_to_string(SiteShard::EmbedderSites),
            "embedder-sites"
        );
    }

    #[test]
    fn stream_output_uses_name() {
        assert_eq!(SiteShard::Default.to_string(), "default");
        assert_eq!(format!("{}", SiteShard::EmbedderSites), "embedder-sites");
    }
}
