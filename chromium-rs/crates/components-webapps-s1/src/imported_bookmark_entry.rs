// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/user_data_importer/common/imported_bookmark_entry.{h,cc}`.

use chromium_base::time::Time;
use components_enterprise_s3::filter_annotation::Uuid;
use url_s2::gurl::GURL;

/// `user_data_importer::ImportedBookmarkEntry`: a bookmark or a folder that is
/// imported from another browser.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportedBookmarkEntry {
    pub in_toolbar: bool,
    pub is_folder: bool,
    pub url: GURL,
    /// The titles of the folders that hold the entry, from the outermost one.
    pub path: Vec<Vec<u16>>,
    pub title: Vec<u16>,
    pub creation_time: Time,
    pub last_visit_time: Option<Time>,
    pub uuid: Option<Uuid>,
    pub synced: Option<bool>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    #[test]
    fn default_entry_is_not_in_the_toolbar_and_not_a_folder() {
        let entry = ImportedBookmarkEntry::default();
        assert!(!entry.in_toolbar);
        assert!(!entry.is_folder);
        assert!(entry.path.is_empty());
        assert!(entry.last_visit_time.is_none());
        assert!(entry.uuid.is_none());
        assert!(entry.synced.is_none());
    }

    #[test]
    fn equality_compares_every_field() {
        let mut a = ImportedBookmarkEntry {
            url: gurl("https://example.com/"),
            title: vec![u16::from(b'a')],
            ..ImportedBookmarkEntry::default()
        };
        let b = a.clone();
        assert_eq!(a, b);
        a.synced = Some(true);
        assert_ne!(a, b);
        a.synced = None;
        a.path.push(vec![u16::from(b'f')]);
        assert_ne!(a, b);
    }
}
