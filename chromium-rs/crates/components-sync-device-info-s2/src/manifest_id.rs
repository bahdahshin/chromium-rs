// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/webapps/common/manifest_id.h` and `.cc`: the manifest `id` of a
//! web app, a URL without its `#fragment`.

use std::fmt;

use url_parse_s1::Url;
use url_s2::gurl::GURL;

/// `webapps::ValidManifestId`.
///
/// The URL is always valid and has no fragment. Equality, ordering and
/// hashing use the URL, as in C++.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ValidManifestId {
    url: GURL,
}

impl ValidManifestId {
    /// `ValidManifestId::Create(std::string_view url_str)`: parses `url_str`
    /// as an absolute URL, strips its fragment, and returns `None` if the
    /// URL is not valid.
    pub fn create(url_str: &str) -> Option<ValidManifestId> {
        let url = url_parse_s1::gurl(url_str);
        if !url.is_valid() {
            return None;
        }
        Some(ValidManifestId::new(url))
    }

    /// `ValidManifestId::Create(const GURL& url)`: strips the fragment of
    /// `url`, and returns `None` if `url` is not valid.
    pub fn create_from_gurl(url: &GURL) -> Option<ValidManifestId> {
        if !url.is_valid() {
            return None;
        }
        Some(ValidManifestId::new(url.clone()))
    }

    /// `explicit ValidManifestId(GURL url)`: keeps `url` without its
    /// fragment.
    ///
    /// # Panics
    ///
    /// Panics if the URL is not valid, as the C++ `CHECK` does.
    pub fn new(url: GURL) -> ValidManifestId {
        let url = url.get_without_ref(&Url::default());
        assert!(url.is_valid(), "ValidManifestId requires a valid URL");
        ValidManifestId { url }
    }

    /// `ValidManifestId::is_valid()`.
    pub fn is_valid(&self) -> bool {
        self.url.is_valid()
    }

    /// `ValidManifestId::spec()`: the canonical spec bytes.
    ///
    /// # Panics
    ///
    /// Panics if the URL is not valid, as the C++ `CHECK` does.
    pub fn spec(&self) -> &[u8] {
        assert!(self.is_valid(), "ValidManifestId is not valid");
        self.url.spec()
    }

    /// `ValidManifestId::value()`: the URL without its fragment.
    ///
    /// # Panics
    ///
    /// Panics if the URL is not valid, as the C++ `CHECK` does.
    pub fn value(&self) -> &GURL {
        assert!(self.is_valid(), "ValidManifestId is not valid");
        &self.url
    }
}

/// `ValidManifestId::operator==(const GURL& other)`: an invalid `other` is
/// never equal. Otherwise the fragment of `other` is ignored.
impl PartialEq<GURL> for ValidManifestId {
    fn eq(&self, other: &GURL) -> bool {
        if !other.is_valid() {
            return false;
        }
        self.url == other.get_without_ref(&Url::default())
    }
}

impl PartialEq<ValidManifestId> for GURL {
    fn eq(&self, other: &ValidManifestId) -> bool {
        other == self
    }
}

/// `operator<<(std::ostream&, const ValidManifestId&)`: writes the value.
impl fmt::Display for ValidManifestId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.value())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn hashing() {
        let id1 = ValidManifestId::create("https://example.com/app");
        let id2 = ValidManifestId::create("https://example.com/app");
        let id3 = ValidManifestId::create("https://other.com/app");
        assert!(id1.is_some());
        assert!(id2.is_some());
        assert!(id3.is_some());
        let mut set = HashSet::new();
        set.insert(id1.clone());
        assert!(set.contains(&id2));
        assert!(!set.contains(&id3));
    }

    #[test]
    fn create_from_string() {
        let id1 = ValidManifestId::create("https://example.com/app");
        let id1 = id1.expect("a valid manifest id");
        assert!(id1.value().is_valid());
        assert_eq!(id1.spec(), b"https://example.com/app");

        assert!(ValidManifestId::create("not_a_url").is_none());
        assert!(ValidManifestId::create("").is_none());
    }

    #[test]
    fn create_from_gurl() {
        let url = url_parse_s1::gurl("https://example.com/start");
        let id1 = ValidManifestId::create_from_gurl(&url);
        let id1 = id1.expect("a valid manifest id");
        assert!(url == *id1.spec());

        let invalid_url = GURL::default();
        assert!(ValidManifestId::create_from_gurl(&invalid_url).is_none());

        let invalid = url_parse_s1::gurl("str_invalid");
        assert!(ValidManifestId::create_from_gurl(&invalid).is_none());
    }

    #[test]
    fn constructors() {
        let url = url_parse_s1::gurl("https://example.com/");
        let id1 = ValidManifestId::new(url.clone());
        assert!(*id1.value() == url);
        let id2 = id1.clone();
        assert!(*id2.value() == url);
    }

    #[test]
    #[should_panic]
    fn new_panics_on_invalid_url() {
        let _ = ValidManifestId::new(GURL::default());
    }

    #[test]
    fn spec() {
        let id = ValidManifestId::create("https://example.com/app");
        let id = id.expect("a valid manifest id");
        assert_eq!(id.spec(), b"https://example.com/app");
    }

    #[test]
    fn strips_ref() {
        let id1 = ValidManifestId::create("https://example.com/app.html#ref");
        let id1 = id1.expect("a valid manifest id");
        assert_eq!(id1.spec(), b"https://example.com/app.html");

        let url_with_ref = url_parse_s1::gurl("https://example.com/app.html#ref");
        let id2 = ValidManifestId::create_from_gurl(&url_with_ref);
        let id2 = id2.expect("a valid manifest id");
        assert_eq!(id2.spec(), b"https://example.com/app.html");
    }

    #[test]
    fn operators() {
        let id1 = ValidManifestId::create("https://a.com/").expect("a valid manifest id");
        let id2 = ValidManifestId::create("https://a.com/").expect("a valid manifest id");
        let id3 = ValidManifestId::create("https://b.com/").expect("a valid manifest id");
        assert_eq!(id1, id2);
        assert_ne!(id1, id3);
        assert_eq!(format!("{id1}"), "https://a.com/");
    }

    #[test]
    fn compare_with_gurl() {
        let url_str = "https://example.com/app";
        let id = ValidManifestId::create(url_str).expect("a valid manifest id");
        let url = url_parse_s1::gurl(url_str);
        let different_url = url_parse_s1::gurl("https://other.com/app");

        assert!(id == url);
        assert!(url == id);
        assert!(!(id != url));
        assert!(!(url != id));

        let url_with_ref = url_parse_s1::gurl(&format!("{url_str}#ref"));
        assert!(id == url_with_ref);
        assert!(url_with_ref == id);

        assert!(id != different_url);
        assert!(different_url != id);
    }
}
