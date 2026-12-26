// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_store/interactions_stats.h`.

use chromium_base::time::Time;
use url_s2::gurl::GURL;

/// Stored statistics of the user's interactions with a site's bubble.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InteractionsStats {
    /// The domain of the site.
    pub origin_domain: GURL,
    /// The value of the username, as UTF-16 code units.
    pub username_value: Vec<u16>,
    /// Number of times the user dismissed the bubble.
    pub dismissal_count: i32,
    /// The date when the row was updated.
    pub update_time: Time,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        let stats = InteractionsStats::default();
        assert!(stats.username_value.is_empty());
        assert_eq!(stats.dismissal_count, 0);
        assert_eq!(stats.update_time, Time::default());
        assert_eq!(stats, InteractionsStats::default());
    }
}
