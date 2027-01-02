// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/components/onc/certificate_scope.h` and `.cc`.

use chromium_base::value::Dict;
use components_viz_s1::onc_constants::scope;

/// `chromeos::onc::CertificateScope`. An empty extension id means the scope
/// is not restricted to an extension.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CertificateScope {
    /// If empty, the scope is not restricted to an extension.
    extension_id: String,
}

impl CertificateScope {
    /// Only used by the constructors below, as in the C++.
    fn new(extension_id: &str) -> Self {
        Self {
            extension_id: extension_id.to_string(),
        }
    }

    /// Creates a CertificateScope for a chrome extension with the id
    /// `extension_id`.
    pub fn for_extension(extension_id: &str) -> Self {
        Self::new(extension_id)
    }

    /// Creates a CertificateScope for certificates that should apply in the
    /// default scope (`CertificateScope::Default()` in the C++). For Chrome OS
    /// user ONC policy this means the whole user Profile. For Chrome OS device
    /// ONC policy it means the sign-in webview and all sign-in screen
    /// extensions.
    pub fn default_scope() -> Self {
        Self::new("")
    }

    /// Parses a CertificateScope from `scope_dict`, the ONC "Scope" object.
    /// Returns `None` if `Type` or `Id` is missing or is not a string, or if
    /// `Type` is neither `Default` nor `Extension`.
    pub fn parse_from_onc_value(scope_dict: &Dict) -> Option<Self> {
        let scope_type = scope_dict.get(scope::TYPE)?.as_str()?;
        let scope_id = scope_dict.get(scope::ID)?.as_str()?;
        if scope_type == scope::DEFAULT {
            return Some(Self::default_scope());
        }
        if scope_type == scope::EXTENSION {
            return Some(Self::for_extension(scope_id));
        }
        None
    }

    /// True if the scope is restricted to an extension.
    pub fn is_extension_scoped(&self) -> bool {
        !self.extension_id.is_empty()
    }

    /// The extension id. Empty for the default scope.
    pub fn extension_id(&self) -> &str {
        &self.extension_id
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::Value;

    fn scope_dict(scope_type: Option<&str>, id: Option<&str>) -> Dict {
        let mut dict = Dict::new();
        if let Some(scope_type) = scope_type {
            dict.insert(scope::TYPE.to_string(), Value::String(scope_type.into()));
        }
        if let Some(id) = id {
            dict.insert(scope::ID.to_string(), Value::String(id.into()));
        }
        dict
    }

    #[test]
    fn default_scope_is_not_extension_scoped() {
        let scope = CertificateScope::default_scope();
        assert!(!scope.is_extension_scoped());
        assert_eq!(scope.extension_id(), "");
    }

    #[test]
    fn for_extension_is_extension_scoped() {
        let scope = CertificateScope::for_extension("abcdef");
        assert!(scope.is_extension_scoped());
        assert_eq!(scope.extension_id(), "abcdef");
    }

    #[test]
    fn parse_default_and_extension() {
        let default = scope_dict(Some(scope::DEFAULT), Some("ignored"));
        assert_eq!(
            CertificateScope::parse_from_onc_value(&default),
            Some(CertificateScope::default_scope())
        );
        let extension = scope_dict(Some(scope::EXTENSION), Some("abcdef"));
        assert_eq!(
            CertificateScope::parse_from_onc_value(&extension),
            Some(CertificateScope::for_extension("abcdef"))
        );
    }

    #[test]
    fn parse_rejects_missing_and_unknown() {
        assert_eq!(
            CertificateScope::parse_from_onc_value(&scope_dict(None, Some("x"))),
            None
        );
        assert_eq!(
            CertificateScope::parse_from_onc_value(&scope_dict(Some(scope::DEFAULT), None)),
            None
        );
        assert_eq!(
            CertificateScope::parse_from_onc_value(&scope_dict(Some("Other"), Some("x"))),
            None
        );
        let mut not_a_string = Dict::new();
        not_a_string.insert(scope::TYPE.to_string(), Value::Int(1));
        not_a_string.insert(scope::ID.to_string(), Value::String("x".into()));
        assert_eq!(CertificateScope::parse_from_onc_value(&not_a_string), None);
    }

    #[test]
    fn ordering_compares_extension_ids() {
        assert!(CertificateScope::default_scope() < CertificateScope::for_extension("a"));
        assert!(CertificateScope::for_extension("a") < CertificateScope::for_extension("b"));
        assert_eq!(
            CertificateScope::for_extension("a"),
            CertificateScope::for_extension("a")
        );
    }
}
