// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/x509_cert_types.h` and `net/cert/x509_cert_types.cc`.
//!
//! The [`net_ssl_s1::x509_certificate::CertPrincipal`] fields are in
//! `net-ssl-s1`. This module adds the methods of the C++ struct as an extension
//! trait, [`CertPrincipalExt`].
//!
//! The C++ `ParseDistinguishedName` calls BoringSSL's `bssl::ParseName` and
//! `X509NameAttribute::ValueAsStringWithUnsafeOptions`. BoringSSL is not
//! ported: [`NameParser`] and [`X509NameAttribute`] are the calls that this
//! module makes, and the caller implements them. The attribute dispatch and the
//! rules for repeated attributes are in this module.

use net_ssl_s1::x509_certificate::CertPrincipal;

/// The OID values of the attributes of a distinguished name, as the bytes of
/// the OID value (without the tag and the length), which is what the BoringSSL
/// constants `kTypeCommonNameOid` and the others hold.
pub const TYPE_COMMON_NAME_OID: &[u8] = &[0x55, 0x04, 0x03];
/// `kTypeLocalityNameOid`.
pub const TYPE_LOCALITY_NAME_OID: &[u8] = &[0x55, 0x04, 0x07];
/// `kTypeStateOrProvinceNameOid`.
pub const TYPE_STATE_OR_PROVINCE_NAME_OID: &[u8] = &[0x55, 0x04, 0x08];
/// `kTypeCountryNameOid`.
pub const TYPE_COUNTRY_NAME_OID: &[u8] = &[0x55, 0x04, 0x06];
/// `kTypeOrganizationNameOid`.
pub const TYPE_ORGANIZATION_NAME_OID: &[u8] = &[0x55, 0x04, 0x0a];
/// `kTypeOrganizationUnitNameOid`.
pub const TYPE_ORGANIZATION_UNIT_NAME_OID: &[u8] = &[0x55, 0x04, 0x0b];

/// `CertPrincipal::PrintableStringHandling`. Do not use the non-default
/// handling without consulting the //net owners. The meanings match
/// `bssl::X509NameAttribute::PrintableStringHandling`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PrintableStringHandling {
    #[default]
    Default,
    AllowAscii,
    AsUtf8Hack,
}

/// One attribute of a relative distinguished name (`bssl::X509NameAttribute`).
pub trait X509NameAttribute {
    /// The type of the attribute, as the bytes of its OID value.
    fn type_oid(&self) -> &[u8];

    /// `ValueAsStringWithUnsafeOptions`: the value as UTF-8, or `None` when the
    /// value cannot be decoded.
    fn value_as_string_with_unsafe_options(
        &self,
        handling: PrintableStringHandling,
    ) -> Option<String>;
}

/// `bssl::ParseName`: the attributes of each relative distinguished name, in
/// order, or `None` when the name is not valid BER.
pub trait NameParser {
    fn parse_name(&self, ber_name_data: &[u8]) -> Option<Vec<Vec<Box<dyn X509NameAttribute>>>>;
}

/// The methods of `CertPrincipal` that are not fields.
pub trait CertPrincipalExt {
    /// `ParseDistinguishedName`: fills the fields from the BER name. The first
    /// common name, locality, state and country win; organization and
    /// organizational unit names are all kept, in order.
    fn parse_distinguished_name(
        &mut self,
        parser: &dyn NameParser,
        ber_name_data: &[u8],
        printable_string_handling: PrintableStringHandling,
    ) -> bool;

    /// `GetDisplayName`: the first of the common name, the organization name and
    /// the organizational unit name that is not empty, or the empty string.
    fn get_display_name(&self) -> String;

    /// `EqualsForTesting`: equality of all the fields.
    fn equals_for_testing(&self, other: &CertPrincipal) -> bool;
}

impl CertPrincipalExt for CertPrincipal {
    fn parse_distinguished_name(
        &mut self,
        parser: &dyn NameParser,
        ber_name_data: &[u8],
        printable_string_handling: PrintableStringHandling,
    ) -> bool {
        let Some(rdns) = parser.parse_name(ber_name_data) else {
            return false;
        };
        for rdn in &rdns {
            for name_attribute in rdn {
                let oid = name_attribute.type_oid();
                let handling = printable_string_handling;
                if oid == TYPE_COMMON_NAME_OID {
                    if self.common_name.is_empty() {
                        match name_attribute.value_as_string_with_unsafe_options(handling) {
                            Some(value) => self.common_name = value,
                            None => return false,
                        }
                    }
                } else if oid == TYPE_LOCALITY_NAME_OID {
                    if self.locality_name.is_empty() {
                        match name_attribute.value_as_string_with_unsafe_options(handling) {
                            Some(value) => self.locality_name = value,
                            None => return false,
                        }
                    }
                } else if oid == TYPE_STATE_OR_PROVINCE_NAME_OID {
                    if self.state_or_province_name.is_empty() {
                        match name_attribute.value_as_string_with_unsafe_options(handling) {
                            Some(value) => self.state_or_province_name = value,
                            None => return false,
                        }
                    }
                } else if oid == TYPE_COUNTRY_NAME_OID {
                    if self.country_name.is_empty() {
                        match name_attribute.value_as_string_with_unsafe_options(handling) {
                            Some(value) => self.country_name = value,
                            None => return false,
                        }
                    }
                } else if oid == TYPE_ORGANIZATION_NAME_OID {
                    match name_attribute.value_as_string_with_unsafe_options(handling) {
                        Some(value) => self.organization_names.push(value),
                        None => return false,
                    }
                } else if oid == TYPE_ORGANIZATION_UNIT_NAME_OID {
                    match name_attribute.value_as_string_with_unsafe_options(handling) {
                        Some(value) => self.organization_unit_names.push(value),
                        None => return false,
                    }
                }
            }
        }
        true
    }

    fn get_display_name(&self) -> String {
        if !self.common_name.is_empty() {
            return self.common_name.clone();
        }
        if let Some(first) = self.organization_names.first() {
            return first.clone();
        }
        if let Some(first) = self.organization_unit_names.first() {
            return first.clone();
        }
        String::new()
    }

    fn equals_for_testing(&self, other: &CertPrincipal) -> bool {
        self == other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An attribute whose type and decoded value are given.
    struct FakeAttribute {
        oid: &'static [u8],
        value: Option<&'static str>,
    }

    impl X509NameAttribute for FakeAttribute {
        fn type_oid(&self) -> &[u8] {
            self.oid
        }

        fn value_as_string_with_unsafe_options(
            &self,
            _handling: PrintableStringHandling,
        ) -> Option<String> {
            self.value.map(str::to_string)
        }
    }

    /// A parser that returns the attributes it was made with, and fails on empty
    /// input.
    struct FakeParser {
        rdns: Vec<Vec<(&'static [u8], Option<&'static str>)>>,
    }

    impl NameParser for FakeParser {
        fn parse_name(&self, ber_name_data: &[u8]) -> Option<Vec<Vec<Box<dyn X509NameAttribute>>>> {
            if ber_name_data.is_empty() {
                return None;
            }
            Some(
                self.rdns
                    .iter()
                    .map(|rdn| {
                        rdn.iter()
                            .map(|&(oid, value)| {
                                Box::new(FakeAttribute { oid, value }) as Box<dyn X509NameAttribute>
                            })
                            .collect()
                    })
                    .collect(),
            )
        }
    }

    #[test]
    fn parse_takes_first_common_name_and_all_organizations() {
        let parser = FakeParser {
            rdns: vec![
                vec![(TYPE_COUNTRY_NAME_OID, Some("US"))],
                vec![(TYPE_COMMON_NAME_OID, Some("first"))],
                vec![(TYPE_COMMON_NAME_OID, Some("second"))],
                vec![(TYPE_ORGANIZATION_NAME_OID, Some("Org A"))],
                vec![(TYPE_ORGANIZATION_NAME_OID, Some("Org B"))],
                vec![(TYPE_ORGANIZATION_UNIT_NAME_OID, Some("Unit"))],
                vec![(TYPE_LOCALITY_NAME_OID, Some("Town"))],
                vec![(TYPE_STATE_OR_PROVINCE_NAME_OID, Some("State"))],
            ],
        };
        let mut principal = CertPrincipal::default();
        assert!(principal.parse_distinguished_name(
            &parser,
            b"name",
            PrintableStringHandling::Default
        ));
        assert_eq!(principal.common_name, "first");
        assert_eq!(principal.country_name, "US");
        assert_eq!(principal.locality_name, "Town");
        assert_eq!(principal.state_or_province_name, "State");
        assert_eq!(principal.organization_names, ["Org A", "Org B"]);
        assert_eq!(principal.organization_unit_names, ["Unit"]);
    }

    #[test]
    fn parse_fails_when_the_parser_fails() {
        let parser = FakeParser { rdns: Vec::new() };
        let mut principal = CertPrincipal::default();
        assert!(!principal.parse_distinguished_name(
            &parser,
            b"",
            PrintableStringHandling::Default
        ));
    }

    #[test]
    fn parse_fails_on_an_undecodable_value() {
        let parser = FakeParser {
            rdns: vec![vec![(TYPE_ORGANIZATION_NAME_OID, None)]],
        };
        let mut principal = CertPrincipal::default();
        assert!(!principal.parse_distinguished_name(
            &parser,
            b"name",
            PrintableStringHandling::AllowAscii
        ));
        assert!(principal.organization_names.is_empty());
    }

    #[test]
    fn unknown_attributes_are_ignored() {
        let parser = FakeParser {
            rdns: vec![vec![(&[0x55, 0x04, 0x2a], None)]],
        };
        let mut principal = CertPrincipal::default();
        assert!(principal.parse_distinguished_name(
            &parser,
            b"name",
            PrintableStringHandling::Default
        ));
        assert_eq!(principal, CertPrincipal::default());
    }

    #[test]
    fn display_name_prefers_common_name_then_organization_then_unit() {
        let mut principal = CertPrincipal::default();
        assert_eq!(principal.get_display_name(), "");
        principal.organization_unit_names.push("Unit".to_string());
        assert_eq!(principal.get_display_name(), "Unit");
        principal.organization_names.push("Org".to_string());
        assert_eq!(principal.get_display_name(), "Org");
        principal.common_name = "CN".to_string();
        assert_eq!(principal.get_display_name(), "CN");
    }

    #[test]
    fn equals_for_testing_compares_every_field() {
        let mut a = CertPrincipal::default();
        let b = CertPrincipal::default();
        assert!(a.equals_for_testing(&b));
        a.country_name = "US".to_string();
        assert!(!a.equals_for_testing(&b));
    }
}

#[cfg(test)]
#[path = "x509_cert_types_unittest.rs"]
mod unittest;
