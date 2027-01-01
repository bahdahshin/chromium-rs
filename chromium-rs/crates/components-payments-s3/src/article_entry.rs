// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/web_distiller/core/article_entry.h` and `.cc`.

use url_s2::gurl::GURL;

/// `web_distiller::ArticleEntry`.
#[derive(Clone, Debug, Default)]
pub struct ArticleEntry {
    pub entry_id: String,
    pub title: String,
    pub pages: Vec<GURL>,
}

/// `web_distiller::IsEntryValid`: the entry needs an id, and every page
/// must be a valid URL. An empty page list is valid.
pub fn is_entry_valid(entry: &ArticleEntry) -> bool {
    if entry.entry_id.is_empty() {
        return false;
    }
    entry.pages.iter().all(GURL::is_valid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_entry_valid() {
        let mut entry = ArticleEntry::default();
        assert!(!is_entry_valid(&entry));
        entry.entry_id = "entry0".to_string();
        assert!(is_entry_valid(&entry));
        entry.pages.push(GURL::default());
        assert!(!is_entry_valid(&entry));
        *entry.pages.last_mut().expect("one page was pushed") =
            url_parse_s1::gurl("https://example.com/1");
        assert!(is_entry_valid(&entry));
    }
}
