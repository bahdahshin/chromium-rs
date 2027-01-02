// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/legacy_tech_cookie_issue_details.{h,cc}`.

use url_s2::gurl::GURL;

/// Whether a legacy-technology cookie was read or written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AccessOperation {
    /// The cookie was read. The first enumerator in C++.
    #[default]
    Read,
    /// The cookie was written.
    Write,
}

/// `content::LegacyTechCookieIssueDetails`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LegacyTechCookieIssueDetails {
    pub transfer_or_script_url: GURL,
    pub name: String,
    pub domain: String,
    pub path: String,
    pub access_operation: AccessOperation,
}

impl LegacyTechCookieIssueDetails {
    /// The four-argument constructor of the C++ class.
    pub fn new(
        transfer_or_script_url: GURL,
        name: String,
        domain: String,
        path: String,
        access_operation: AccessOperation,
    ) -> Self {
        Self {
            transfer_or_script_url,
            name,
            domain,
            path,
            access_operation,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructor_keeps_every_field() {
        let url = url_parse_s1::gurl("https://example.test/script.js");
        let details = LegacyTechCookieIssueDetails::new(
            url.clone(),
            "name".to_string(),
            "example.test".to_string(),
            "/".to_string(),
            AccessOperation::Write,
        );
        assert_eq!(details.transfer_or_script_url, url);
        assert_eq!(details.name, "name");
        assert_eq!(details.domain, "example.test");
        assert_eq!(details.path, "/");
        assert_eq!(details.access_operation, AccessOperation::Write);
    }

    #[test]
    fn default_reads_and_has_no_text() {
        let details = LegacyTechCookieIssueDetails::default();
        assert_eq!(details.access_operation, AccessOperation::Read);
        assert!(details.name.is_empty());
        assert!(details.domain.is_empty());
        assert!(details.path.is_empty());
    }
}
