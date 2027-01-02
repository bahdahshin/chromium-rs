// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/no_state_prefetch/browser/no_state_prefetch_config.h`
//! and `.cc`: the limits and timers of NoStatePrefetch.

use chromium_base::time::TimeDelta;
use ui_gfx_s2::geometry::rect::Rect;

/// `prerender::NoStatePrefetchConfig`. The defaults are those of the C++
/// constructor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoStatePrefetchConfig {
    /// Maximum memory use for a prefetched page until it is killed.
    pub max_bytes: usize,
    /// Number of simultaneous prefetch pages from link elements, enforced by
    /// the link manager.
    pub max_link_concurrency: usize,
    /// Number of simultaneous prefetch pages from link elements per launching
    /// page, enforced by the link manager.
    pub max_link_concurrency_per_launcher: usize,
    /// Whether rate limiting is enabled.
    pub rate_limit_enabled: bool,
    /// The maximum time that a prefetch can wait for launch in the link
    /// manager.
    pub max_wait_to_launch: TimeDelta,
    /// The default time to live of a new prefetch. It may be shortened to
    /// `abandon_time_to_live`.
    pub time_to_live: TimeDelta,
    /// How long a prefetch stays after its launcher is gone, before it is
    /// removed. A page is often reached through redirects, so removing it at
    /// once would destroy prefetches just before they are used.
    pub abandon_time_to_live: TimeDelta,
    /// The tab bounds used as the prefetcher tab size when the active tab
    /// cannot be accessed.
    pub default_tab_bounds: Rect,
}

impl Default for NoStatePrefetchConfig {
    fn default() -> Self {
        Self {
            max_bytes: 150 * 1024 * 1024,
            max_link_concurrency: 1,
            max_link_concurrency_per_launcher: 1,
            rate_limit_enabled: true,
            max_wait_to_launch: TimeDelta::from_minutes(4),
            time_to_live: TimeDelta::from_minutes(5),
            abandon_time_to_live: TimeDelta::from_secs(3),
            default_tab_bounds: Rect::new(640, 480),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        let config = NoStatePrefetchConfig::default();
        assert_eq!(150 * 1024 * 1024, config.max_bytes);
        assert_eq!(1, config.max_link_concurrency);
        assert_eq!(1, config.max_link_concurrency_per_launcher);
        assert!(config.rate_limit_enabled);
        assert_eq!(TimeDelta::from_minutes(4), config.max_wait_to_launch);
        assert_eq!(TimeDelta::from_minutes(5), config.time_to_live);
        assert_eq!(TimeDelta::from_secs(3), config.abandon_time_to_live);
        assert_eq!(Rect::new(640, 480), config.default_tab_bounds);
    }
}
