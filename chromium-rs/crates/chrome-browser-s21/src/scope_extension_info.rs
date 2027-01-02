// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/web_applications/scope_extension_info.{h,cc}`.

use std::collections::{BTreeSet, HashMap};

use chromium_base::value::{Dict, Value};
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// The fields of `web_app.proto.WebAppScopeExtension`, which `CreateForProto`
/// reads. A proto2 string that is not set reads as `""`, and a bool as `false`,
/// so the fields are plain values here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WebAppScopeExtensionProto {
    /// `origin`.
    pub origin: String,
    /// `has_origin_wildcard`.
    pub has_origin_wildcard: bool,
    /// `scope`.
    pub scope: String,
}

/// `ScopeExtensionInfo`: one scope extension of a web app.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ScopeExtensionInfo {
    /// The origin of the extension.
    pub origin: Origin,
    /// The scope. It has the same origin as `origin`, and it has no query or
    /// fragment, as the manifest scope rules say.
    pub scope: GURL,
    /// Whether the origin has a wildcard.
    pub has_origin_wildcard: bool,
}

/// `ScopeExtensions`: `base::flat_set<ScopeExtensionInfo>`.
pub type ScopeExtensions = BTreeSet<ScopeExtensionInfo>;

/// `ScopeExtensionMap`: `std::unordered_map<std::string, ScopeExtensionInfo>`.
pub type ScopeExtensionMap = HashMap<String, ScopeExtensionInfo>;

impl ScopeExtensionInfo {
    /// `CreateForOrigin`.
    pub fn create_for_origin(origin: Origin, has_origin_wildcard: bool) -> Self {
        let scope = origin.get_url(&url_parse_s1::Url::default());
        Self::new(origin, scope, has_origin_wildcard)
    }

    /// `CreateForScope`.
    pub fn create_for_scope(scope: GURL, has_origin_wildcard: bool) -> Self {
        let origin = Origin::create(&url_parse_s1::Url::default(), &scope);
        Self::new(origin, scope, has_origin_wildcard)
    }

    /// `CreateForProto`. Used by the web app database when it makes the proto.
    ///
    /// # Panics
    ///
    /// Panics if the origin is opaque or empty, or if the scope is not valid.
    pub fn create_for_proto(proto: &WebAppScopeExtensionProto) -> Self {
        let deps = url_parse_s1::Url::default();
        let origin = Origin::create(&deps, &url_parse_s1::gurl(&proto.origin));
        assert!(!origin.opaque());
        assert!(origin != Origin::default());
        let scope = url_parse_s1::gurl(&proto.scope);
        assert!(scope.is_valid());
        Self::new(origin, scope, proto.has_origin_wildcard)
    }

    /// `Reset`: the default state.
    pub fn reset(&mut self) {
        self.origin = Origin::default();
        self.scope = GURL::default();
        self.has_origin_wildcard = false;
    }

    /// `AsDebugValue`.
    pub fn as_debug_value(&self) -> Value {
        let mut root = Dict::new();
        root.insert(
            "origin".to_string(),
            Value::String(
                String::from_utf8_lossy(&self.origin.get_debug_string(true)).into_owned(),
            ),
        );
        root.insert(
            "scope".to_string(),
            Value::String(String::from_utf8_lossy(self.scope.possibly_invalid_spec()).into_owned()),
        );
        root.insert(
            "has_origin_wildcard".to_string(),
            Value::Bool(self.has_origin_wildcard),
        );
        Value::Dict(root)
    }

    /// The private constructor. It drops the query and the fragment of `scope`.
    ///
    /// # Panics
    ///
    /// Panics if the scope is not valid after that.
    fn new(origin: Origin, scope: GURL, has_origin_wildcard: bool) -> Self {
        let mut replacements =
            Replacements::<u8>::new(scope.spec(), scope.parsed_for_possibly_invalid_spec());
        replacements.clear_ref();
        replacements.clear_query();
        let scope = scope.replace_components(&url_parse_s1::Url::default(), &replacements);
        assert!(scope.is_valid());
        Self {
            origin,
            scope,
            has_origin_wildcard,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gurl(spec: &str) -> GURL {
        url_parse_s1::gurl(spec)
    }

    #[test]
    fn create_for_scope_drops_query_and_fragment() {
        let info = ScopeExtensionInfo::create_for_scope(gurl("https://a.com/x?q=1#f"), true);
        assert_eq!(info.scope.spec(), b"https://a.com/x");
        assert_eq!(
            info.origin,
            Origin::create(&url_parse_s1::Url::default(), &gurl("https://a.com/"))
        );
        assert!(info.has_origin_wildcard);
    }

    #[test]
    fn create_for_origin_uses_origin_url() {
        let origin = Origin::create(&url_parse_s1::Url::default(), &gurl("https://a.com/path"));
        let info = ScopeExtensionInfo::create_for_origin(origin.clone(), false);
        assert_eq!(info.origin, origin);
        assert_eq!(info.scope.spec(), b"https://a.com/");
        assert!(!info.has_origin_wildcard);
    }

    #[test]
    fn create_for_proto_reads_fields() {
        let proto = WebAppScopeExtensionProto {
            origin: "https://b.com".to_string(),
            has_origin_wildcard: true,
            scope: "https://b.com/app/?x#y".to_string(),
        };
        let info = ScopeExtensionInfo::create_for_proto(&proto);
        assert_eq!(info.scope.spec(), b"https://b.com/app/");
        assert!(info.has_origin_wildcard);
    }

    #[test]
    #[should_panic]
    fn create_for_proto_rejects_opaque_origin() {
        let proto = WebAppScopeExtensionProto {
            origin: String::new(),
            has_origin_wildcard: false,
            scope: "https://b.com/".to_string(),
        };
        ScopeExtensionInfo::create_for_proto(&proto);
    }

    #[test]
    #[should_panic]
    fn create_for_proto_rejects_invalid_scope() {
        let proto = WebAppScopeExtensionProto {
            origin: "https://b.com".to_string(),
            has_origin_wildcard: false,
            scope: String::new(),
        };
        ScopeExtensionInfo::create_for_proto(&proto);
    }

    #[test]
    fn reset_sets_default_state() {
        let mut info = ScopeExtensionInfo::create_for_scope(gurl("https://a.com/"), true);
        info.reset();
        // A default origin is opaque, and each one has its own nonce.
        assert!(info.origin.opaque());
        assert_eq!(info.scope, GURL::default());
        assert!(!info.has_origin_wildcard);
    }

    #[test]
    fn debug_value_has_three_fields() {
        let info = ScopeExtensionInfo::create_for_scope(gurl("https://a.com/x"), true);
        let Value::Dict(dict) = info.as_debug_value() else {
            panic!("debug value is a dictionary");
        };
        assert_eq!(dict.len(), 3);
        assert_eq!(
            dict.get("origin"),
            Some(&Value::String("https://a.com".to_string()))
        );
        assert_eq!(
            dict.get("scope"),
            Some(&Value::String("https://a.com/x".to_string()))
        );
        assert_eq!(dict.get("has_origin_wildcard"), Some(&Value::Bool(true)));
    }
}
