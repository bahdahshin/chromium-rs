// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/certificate_matching/certificate_principal_pattern.{h,cc}`.
//!
//! A pattern matches the common name, locality, organization and organizational
//! unit of a certificate principal. An empty field puts no constraint on the
//! principal.

use chromium_base::value::Dict;
use net_ssl_s1::x509_certificate::CertPrincipal;

/// `CertificatePrincipalPattern`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CertificatePrincipalPattern {
    common_name: String,
    locality: String,
    organization: String,
    organization_unit: String,
}

impl CertificatePrincipalPattern {
    /// `CertificatePrincipalPattern()`: a pattern that matches every principal.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a pattern that requires an exact equality with the given fields.
    /// An empty field puts no constraint on the principal field.
    pub fn with_fields(
        common_name: String,
        locality: String,
        organization: String,
        organization_unit: String,
    ) -> Self {
        Self {
            common_name,
            locality,
            organization,
            organization_unit,
        }
    }

    /// `Empty`: true if all fields are empty. Such a pattern matches every
    /// principal.
    pub fn empty(&self) -> bool {
        self.common_name.is_empty()
            && self.locality.is_empty()
            && self.organization.is_empty()
            && self.organization_unit.is_empty()
    }

    /// `Matches`: true if the pattern matches `principal`.
    pub fn matches(&self, principal: &CertPrincipal) -> bool {
        if !self.common_name.is_empty() && self.common_name != principal.common_name {
            return false;
        }
        if !self.locality.is_empty() && self.locality != principal.locality_name {
            return false;
        }
        if !self.organization.is_empty()
            && !principal.organization_names.contains(&self.organization)
        {
            return false;
        }
        if !self.organization_unit.is_empty()
            && !principal
                .organization_unit_names
                .contains(&self.organization_unit)
        {
            return false;
        }
        true
    }

    /// `common_name()`.
    pub fn common_name(&self) -> &str {
        &self.common_name
    }

    /// `locality()`.
    pub fn locality(&self) -> &str {
        &self.locality
    }

    /// `organization()`.
    pub fn organization(&self) -> &str {
        &self.organization
    }

    /// `organization_unit()`.
    pub fn organization_unit(&self) -> &str {
        &self.organization_unit
    }

    /// `ParseFromOptionalDict`: reads the four fields from `dict`, with the
    /// given keys. A missing key, or a value that is not a string, leaves the
    /// field empty. `None`, which is `nullptr` in C++, gives an empty pattern.
    pub fn parse_from_optional_dict(
        dict: Option<&Dict>,
        key_common_name: &str,
        key_locality: &str,
        key_organization: &str,
        key_organization_unit: &str,
    ) -> Self {
        let Some(dict) = dict else {
            return Self::new();
        };
        Self::with_fields(
            get_optional_string_key(dict, key_common_name),
            get_optional_string_key(dict, key_locality),
            get_optional_string_key(dict, key_organization),
            get_optional_string_key(dict, key_organization_unit),
        )
    }
}

/// `GetOptionalStringKey`: the string under `key`, or empty.
fn get_optional_string_key(dict: &Dict, key: &str) -> String {
    dict.get(key)
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .to_owned()
}

#[cfg(test)]
mod tests {
    use chromium_base::value::Value;

    use super::*;

    const KEY_CN: &str = "CN";
    const KEY_L: &str = "L";
    const KEY_O: &str = "O";
    const KEY_OU: &str = "OU";

    #[test]
    fn empty_pattern() {
        let pattern = CertificatePrincipalPattern::new();
        assert!(pattern.empty());
        assert!(pattern.matches(&CertPrincipal::default()));

        let principal = CertPrincipal {
            common_name: "CN".to_owned(),
            ..CertPrincipal::default()
        };
        assert!(pattern.matches(&principal));
    }

    #[test]
    fn matching_only_cn() {
        let pattern = CertificatePrincipalPattern::with_fields(
            "CN".to_owned(),
            String::new(),
            String::new(),
            String::new(),
        );
        assert!(!pattern.empty());
        assert!(!pattern.matches(&CertPrincipal::default()));

        let principal = CertPrincipal {
            common_name: "CN".to_owned(),
            ..CertPrincipal::default()
        };
        assert!(pattern.matches(&principal));

        let wrong = CertPrincipal {
            common_name: "CNIsWrong".to_owned(),
            ..CertPrincipal::default()
        };
        assert!(!pattern.matches(&wrong));

        let other_fields = CertPrincipal {
            common_name: "CN".to_owned(),
            locality_name: "NotRelevant".to_owned(),
            ..CertPrincipal::default()
        };
        assert!(pattern.matches(&other_fields));
    }

    #[test]
    fn matching_everything() {
        let pattern = CertificatePrincipalPattern::with_fields(
            "CN".to_owned(),
            "L".to_owned(),
            "O".to_owned(),
            "OU".to_owned(),
        );
        assert!(!pattern.empty());

        // Matches an empty CertPrincipal: no.
        assert!(!pattern.matches(&CertPrincipal::default()));

        let mut principal = CertPrincipal {
            common_name: "CN".to_owned(),
            ..CertPrincipal::default()
        };
        assert!(!pattern.matches(&principal));
        principal.locality_name = "L".to_owned();
        assert!(!pattern.matches(&principal));
        principal.organization_names.push("O".to_owned());
        assert!(!pattern.matches(&principal));
        principal.organization_unit_names.push("OU".to_owned());
        assert!(pattern.matches(&principal));

        // Additional entries in the lists do not make matching fail.
        principal.organization_names.insert(0, "Front".to_owned());
        principal.organization_names.push("Back".to_owned());
        principal
            .organization_unit_names
            .insert(0, "Front".to_owned());
        principal.organization_unit_names.push("Back".to_owned());
        assert!(pattern.matches(&principal));
    }

    #[test]
    fn parse_from_nullptr() {
        let pattern = CertificatePrincipalPattern::parse_from_optional_dict(
            None, KEY_CN, KEY_L, KEY_O, KEY_OU,
        );
        assert!(pattern.empty());
    }

    #[test]
    fn parse_from_empty_dict() {
        let dict = Dict::new();
        let pattern = CertificatePrincipalPattern::parse_from_optional_dict(
            Some(&dict),
            KEY_CN,
            KEY_L,
            KEY_O,
            KEY_OU,
        );
        assert!(pattern.empty());
    }

    #[test]
    fn parse_reads_each_field() {
        let mut dict = Dict::new();
        dict.insert(KEY_CN.to_owned(), Value::String("ValueCN".to_owned()));
        dict.insert(KEY_L.to_owned(), Value::String("ValueL".to_owned()));
        dict.insert(KEY_O.to_owned(), Value::String("ValueO".to_owned()));
        dict.insert(KEY_OU.to_owned(), Value::String("ValueOU".to_owned()));
        let pattern = CertificatePrincipalPattern::parse_from_optional_dict(
            Some(&dict),
            KEY_CN,
            KEY_L,
            KEY_O,
            KEY_OU,
        );
        assert!(!pattern.empty());
        assert_eq!(pattern.common_name(), "ValueCN");
        assert_eq!(pattern.locality(), "ValueL");
        assert_eq!(pattern.organization(), "ValueO");
        assert_eq!(pattern.organization_unit(), "ValueOU");
    }

    #[test]
    fn parse_leaves_a_field_empty_when_it_is_not_a_string() {
        let mut dict = Dict::new();
        dict.insert(KEY_CN.to_owned(), Value::Int(5));
        let pattern = CertificatePrincipalPattern::parse_from_optional_dict(
            Some(&dict),
            KEY_CN,
            KEY_L,
            KEY_O,
            KEY_OU,
        );
        assert!(pattern.empty());
    }
}
