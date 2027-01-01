// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/offline_pages/core/offline_page_visuals.h` and `.cc`.
//!
//! `ToString()` is declared in the header and defined in
//! `components/offline_pages/core/model/offline_page_test_utils.cc`. It is
//! ported here from that definition.

use std::cmp::Ordering;
use std::fmt;

use chromium_base::strings::base64_encode;
use chromium_base::time::Time;

use crate::offline_store_utils::to_database_time;

/// `OfflinePageVisuals`: the thumbnail and favicon of an offline page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OfflinePageVisuals {
    /// The primary key/ID for the page in offline pages internal database.
    pub offline_id: i64,
    /// The time at which the visuals can be removed from the table, but only
    /// if the offline_id does not match an offline_id in the offline pages
    /// table.
    pub expiration: Time,
    /// The thumbnail raw image data.
    pub thumbnail: Vec<u8>,
    /// The favicon raw image data.
    pub favicon: Vec<u8>,
}

impl OfflinePageVisuals {
    /// `OfflinePageVisuals(offline_id, expiration, thumbnail, favicon)`.
    pub fn new(offline_id: i64, expiration: Time, thumbnail: &[u8], favicon: &[u8]) -> Self {
        Self {
            offline_id,
            expiration,
            thumbnail: thumbnail.to_vec(),
            favicon: favicon.to_vec(),
        }
    }
}

impl PartialOrd for OfflinePageVisuals {
    /// `OfflinePageVisuals::operator<`: orders by the offline id only.
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        self.offline_id.partial_cmp(&other.offline_id)
    }
}

impl fmt::Display for OfflinePageVisuals {
    /// `OfflinePageVisuals::ToString()`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "OfflinePageVisuals(id={}, expiration={}, thumbnail={}, favicon={})",
            self.offline_id,
            to_database_time(self.expiration),
            base64_encode(&self.thumbnail),
            base64_encode(&self.favicon),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::offline_store_utils::from_database_time;

    const THUMBNAIL: &[u8] = b"abc123";
    const FAVICON: &[u8] = b"favicondata";

    fn test_time() -> Time {
        from_database_time(42)
    }

    #[test]
    fn construct() {
        let visuals = OfflinePageVisuals::new(1, test_time(), THUMBNAIL, FAVICON);
        assert_eq!(visuals.offline_id, 1);
        assert_eq!(visuals.expiration, test_time());
        assert_eq!(visuals.thumbnail, THUMBNAIL);
        assert_eq!(visuals.favicon, FAVICON);
    }

    #[test]
    fn equal() {
        let visuals = OfflinePageVisuals::new(1, test_time(), THUMBNAIL, FAVICON);
        let copy = visuals.clone();
        assert_eq!(copy.offline_id, 1);
        assert_eq!(copy.expiration, test_time());
        assert_eq!(copy.thumbnail, THUMBNAIL);
        assert_eq!(copy.favicon, FAVICON);
        assert_eq!(copy, visuals);
    }

    #[test]
    fn compare() {
        let visuals_a = OfflinePageVisuals::new(1, test_time(), THUMBNAIL, FAVICON);
        let visuals_b = OfflinePageVisuals::new(2, test_time(), THUMBNAIL, FAVICON);
        assert_eq!(visuals_a.partial_cmp(&visuals_b), Some(Ordering::Less));
        assert_eq!(visuals_b.partial_cmp(&visuals_a), Some(Ordering::Greater));
        assert_eq!(visuals_a.partial_cmp(&visuals_a), Some(Ordering::Equal));
    }

    #[test]
    fn to_string() {
        let visuals = OfflinePageVisuals::new(1, test_time(), THUMBNAIL, FAVICON);
        assert_eq!(
            visuals.to_string(),
            "OfflinePageVisuals(id=1, expiration=42, thumbnail=YWJjMTIz, \
             favicon=ZmF2aWNvbmRhdGE=)"
        );
    }
}
