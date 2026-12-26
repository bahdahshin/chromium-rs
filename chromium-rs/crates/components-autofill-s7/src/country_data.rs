// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/geo/country_data.h` and `.cc`.
//!
//! The C++ `FixedCountryCode` is a two byte key, so the port uses `&str` keys.
//! The C++ `CHECK_EQ` on the size of a key is the `assert_eq!` of the tests of
//! the table; the table itself holds only two letter codes.
//!
//! The table is generated from the C++ header, line by line, so that every
//! country and its requirement are copied exactly.

/// `RequiredFieldsForAddressImport`: bits that say which fields an address
/// import needs for a country. The C++ enumerators are the associated
/// constants.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RequiredFieldsForAddressImport(pub u8);

impl RequiredFieldsForAddressImport {
    pub const ADDRESS_REQUIRES_CITY: Self = Self(1 << 0);
    pub const ADDRESS_REQUIRES_STATE: Self = Self(1 << 1);
    pub const ADDRESS_REQUIRES_ZIP: Self = Self(1 << 2);
    pub const ADDRESS_REQUIRES_LINE1: Self = Self(1 << 3);
    pub const ADDRESS_REQUIRES_ZIP_OR_STATE: Self = Self(1 << 4);
    pub const ADDRESS_REQUIRES_LINE1_OR_HOUSE_NUMBER: Self = Self(1 << 5);
    pub const ADDRESS_REQUIRES_LINE1_CITY: Self =
        Self(Self::ADDRESS_REQUIRES_LINE1.0 | Self::ADDRESS_REQUIRES_CITY.0);
    pub const ADDRESS_REQUIRES_LINE1_ZIP: Self =
        Self(Self::ADDRESS_REQUIRES_LINE1.0 | Self::ADDRESS_REQUIRES_ZIP.0);
    pub const ADDRESS_REQUIRES_LINE1_STATE: Self =
        Self(Self::ADDRESS_REQUIRES_LINE1.0 | Self::ADDRESS_REQUIRES_STATE.0);
    pub const ADDRESS_REQUIRES_LINE1_CITY_STATE: Self = Self(
        Self::ADDRESS_REQUIRES_LINE1.0
            | Self::ADDRESS_REQUIRES_CITY.0
            | Self::ADDRESS_REQUIRES_STATE.0,
    );
    pub const ADDRESS_REQUIRES_LINE1_STATE_ZIP: Self = Self(
        Self::ADDRESS_REQUIRES_LINE1.0
            | Self::ADDRESS_REQUIRES_STATE.0
            | Self::ADDRESS_REQUIRES_ZIP.0,
    );
    pub const ADDRESS_REQUIRES_LINE1_CITY_ZIP: Self = Self(
        Self::ADDRESS_REQUIRES_LINE1.0
            | Self::ADDRESS_REQUIRES_CITY.0
            | Self::ADDRESS_REQUIRES_ZIP.0,
    );
    pub const ADDRESS_REQUIRES_LINE1_CITY_STATE_ZIP: Self = Self(
        Self::ADDRESS_REQUIRES_LINE1.0
            | Self::ADDRESS_REQUIRES_CITY.0
            | Self::ADDRESS_REQUIRES_STATE.0
            | Self::ADDRESS_REQUIRES_ZIP.0,
    );
    pub const ADDRESS_REQUIRES_LINE1_CITY_AND_ZIP_OR_STATE: Self =
        Self(Self::ADDRESS_REQUIRES_LINE1_CITY.0 | Self::ADDRESS_REQUIRES_ZIP_OR_STATE.0);
    pub const ADDRESS_REQUIRES_ZIP_AND_LINE1_OR_HOUSE_NUMBER: Self =
        Self(Self::ADDRESS_REQUIRES_ZIP.0 | Self::ADDRESS_REQUIRES_LINE1_OR_HOUSE_NUMBER.0);
    pub const ADDRESS_REQUIREMENTS_UNKNOWN: Self = Self::ADDRESS_REQUIRES_LINE1_CITY_STATE_ZIP;
}

/// `kCountryAddressImportRequirementsData`: the required fields for address import of
/// each country, sorted by country code.
pub const COUNTRY_ADDRESS_IMPORT_REQUIREMENTS_DATA: &[(&str, RequiredFieldsForAddressImport)] = &[
    (
        "AC",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    ("AD", RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1),
    (
        "AE",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_STATE,
    ),
    (
        "AF",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    ("AG", RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1),
    (
        "AI",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "AL",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "AM",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "AO",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "AQ",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "AR",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "AS",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_STATE_ZIP,
    ),
    (
        "AT",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "AU",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_STATE_ZIP,
    ),
    (
        "AW",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "AX",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "AZ",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "BA",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "BB",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "BD",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "BE",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "BF",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "BG",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "BH",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "BI",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "BJ",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "BL",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "BM",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "BN",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "BO",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "BQ",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "BR",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_STATE_ZIP,
    ),
    (
        "BS",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "BT",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "BV",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "BW",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "BY",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "BZ",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "CA",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_STATE_ZIP,
    ),
    (
        "CC",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "CD",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "CF",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "CG",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "CH",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "CI",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "CK",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "CL",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "CM",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "CN",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_STATE_ZIP,
    ),
    (
        "CO",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_STATE,
    ),
    (
        "CR",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_STATE,
    ),
    (
        "CU",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "CV",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "CW",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "CX",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "CY",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "CZ",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "DE",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "DJ",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "DK",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "DM",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "DO",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "DZ",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "EC",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "EE",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "EG",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "EH",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "ER",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "ES",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_STATE_ZIP,
    ),
    (
        "ET",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "FI",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "FJ",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "FK",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "FM",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_STATE_ZIP,
    ),
    (
        "FO",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "FR",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "GA",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "GB",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "GD",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "GE",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "GF",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "GG",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "GH",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    ("GI", RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1),
    (
        "GL",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "GM",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "GN",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "GP",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "GQ",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "GR",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "GS",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "GT",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "GU",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "GW",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "GY",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "HK",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_STATE,
    ),
    (
        "HM",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "HN",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_STATE,
    ),
    (
        "HR",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "HT",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "HU",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "ID",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_STATE,
    ),
    (
        "IE",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "IL",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "IM",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "IN",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_STATE_ZIP,
    ),
    (
        "IO",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "IQ",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_STATE,
    ),
    (
        "IR",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "IS",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "IT",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_STATE_ZIP,
    ),
    (
        "JE",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "JM",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_STATE,
    ),
    (
        "JO",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "JP",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_STATE_ZIP,
    ),
    (
        "KE",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "KG",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "KH",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "KI",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "KM",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "KN",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_STATE,
    ),
    (
        "KP",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "KR",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_STATE_ZIP,
    ),
    (
        "KW",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "KY",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_STATE,
    ),
    (
        "KZ",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "LA",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "LB",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "LC",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "LI",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "LK",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "LR",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "LS",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "LT",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "LU",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "LV",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "LY",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "MA",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "MC",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "MD",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "ME",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "MF",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "MG",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "MH",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_STATE_ZIP,
    ),
    (
        "MK",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "ML",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "MM",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "MN",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    ("MO", RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1),
    (
        "MP",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_STATE_ZIP,
    ),
    (
        "MQ",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "MR",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "MS",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "MT",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "MU",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "MV",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "MW",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "MX",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "MY",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "MZ",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "NA",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "NC",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "NE",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "NF",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "NG",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "NI",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "NL",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "NO",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "NP",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "NR",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_STATE,
    ),
    (
        "NU",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "NZ",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "OM",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "PA",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "PE",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "PF",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_STATE_ZIP,
    ),
    (
        "PG",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_STATE,
    ),
    (
        "PH",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "PK",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "PL",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "PM",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "PN",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "PR",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "PS",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "PT",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "PW",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_STATE_ZIP,
    ),
    (
        "PY",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "QA",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "RE",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "RO",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "RS",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "RU",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "RW",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "SA",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "SB",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "SC",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "SD",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "SE",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "SG",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_ZIP,
    ),
    (
        "SH",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "SI",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "SJ",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "SK",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "SL",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "SM",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_ZIP,
    ),
    (
        "SN",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "SO",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_STATE,
    ),
    (
        "SR",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "SS",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "ST",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "SV",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_STATE,
    ),
    (
        "SX",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "SY",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "SZ",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "TA",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "TC",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "TD",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "TF",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "TG",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "TH",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "TJ",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "TK",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "TL",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "TM",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "TN",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "TO",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "TR",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_STATE,
    ),
    (
        "TT",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "TV",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "TW",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_STATE_ZIP,
    ),
    (
        "TZ",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "UA",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "UG",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "UM",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_STATE,
    ),
    (
        "US",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_STATE_ZIP,
    ),
    (
        "UY",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "UZ",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "VA",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "VC",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "VE",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_STATE,
    ),
    ("VG", RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1),
    (
        "VI",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_STATE_ZIP,
    ),
    (
        "VN",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "VU",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "WF",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "WS",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "XK",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "YE",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "YT",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "ZA",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_ZIP,
    ),
    (
        "ZM",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
    (
        "ZW",
        RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY,
    ),
];

/// `internal::kCountryCodes`: the country codes of the table above, in the same order.
pub const COUNTRY_CODES: &[&str] = &[
    "AC", "AD", "AE", "AF", "AG", "AI", "AL", "AM", "AO", "AQ", "AR", "AS", "AT", "AU", "AW", "AX",
    "AZ", "BA", "BB", "BD", "BE", "BF", "BG", "BH", "BI", "BJ", "BL", "BM", "BN", "BO", "BQ", "BR",
    "BS", "BT", "BV", "BW", "BY", "BZ", "CA", "CC", "CD", "CF", "CG", "CH", "CI", "CK", "CL", "CM",
    "CN", "CO", "CR", "CU", "CV", "CW", "CX", "CY", "CZ", "DE", "DJ", "DK", "DM", "DO", "DZ", "EC",
    "EE", "EG", "EH", "ER", "ES", "ET", "FI", "FJ", "FK", "FM", "FO", "FR", "GA", "GB", "GD", "GE",
    "GF", "GG", "GH", "GI", "GL", "GM", "GN", "GP", "GQ", "GR", "GS", "GT", "GU", "GW", "GY", "HK",
    "HM", "HN", "HR", "HT", "HU", "ID", "IE", "IL", "IM", "IN", "IO", "IQ", "IR", "IS", "IT", "JE",
    "JM", "JO", "JP", "KE", "KG", "KH", "KI", "KM", "KN", "KP", "KR", "KW", "KY", "KZ", "LA", "LB",
    "LC", "LI", "LK", "LR", "LS", "LT", "LU", "LV", "LY", "MA", "MC", "MD", "ME", "MF", "MG", "MH",
    "MK", "ML", "MM", "MN", "MO", "MP", "MQ", "MR", "MS", "MT", "MU", "MV", "MW", "MX", "MY", "MZ",
    "NA", "NC", "NE", "NF", "NG", "NI", "NL", "NO", "NP", "NR", "NU", "NZ", "OM", "PA", "PE", "PF",
    "PG", "PH", "PK", "PL", "PM", "PN", "PR", "PS", "PT", "PW", "PY", "QA", "RE", "RO", "RS", "RU",
    "RW", "SA", "SB", "SC", "SD", "SE", "SG", "SH", "SI", "SJ", "SK", "SL", "SM", "SN", "SO", "SR",
    "SS", "ST", "SV", "SX", "SY", "SZ", "TA", "TC", "TD", "TF", "TG", "TH", "TJ", "TK", "TL", "TM",
    "TN", "TO", "TR", "TT", "TV", "TW", "TZ", "UA", "UG", "UM", "US", "UY", "UZ", "VA", "VC", "VE",
    "VG", "VI", "VN", "VU", "WF", "WS", "XK", "YE", "YT", "ZA", "ZM", "ZW",
];

/// `kCountryCodeAliases`: the alias "UK" is served with the data of "GB".
pub const COUNTRY_CODE_ALIASES: &[(&str, &str)] = &[("UK", "GB")];

/// `CountryDataMap`: the singleton that maps country codes to their data. It
/// holds no state of its own, so the port is a static unit value.
#[derive(Debug)]
pub struct CountryDataMap {
    _private: (),
}

static COUNTRY_DATA_MAP: CountryDataMap = CountryDataMap { _private: () };

impl CountryDataMap {
    /// `CountryDataMap::GetInstance()`.
    pub fn get_instance() -> &'static CountryDataMap {
        &COUNTRY_DATA_MAP
    }

    /// `HasCountryCode`: true if a `CountryData` entry for `country_code` exists.
    pub fn has_country_code(&self, country_code: &str) -> bool {
        COUNTRY_ADDRESS_IMPORT_REQUIREMENTS_DATA
            .binary_search_by_key(&country_code, |(code, _)| code)
            .is_ok()
    }

    /// `HasCountryCodeAlias`: true if there is a country code alias for
    /// `country_code_alias`.
    pub fn has_country_code_alias(&self, country_code_alias: &str) -> bool {
        COUNTRY_CODE_ALIASES
            .iter()
            .any(|(alias, _)| *alias == country_code_alias)
    }

    /// `GetCountryCodeForAlias`: the country code of an alias, or "" if there
    /// is no alias definition.
    pub fn get_country_code_for_alias(&self, country_code_alias: &str) -> &'static str {
        COUNTRY_CODE_ALIASES
            .iter()
            .find(|(alias, _)| *alias == country_code_alias)
            .map_or("", |(_, code)| code)
    }

    /// `GetRequiredFieldsForAddressImport`: the requirement of `country_code`.
    /// `ADDRESS_REQUIREMENTS_UNKNOWN` if no entry exists.
    pub fn get_required_fields_for_address_import(
        &self,
        country_code: &str,
    ) -> RequiredFieldsForAddressImport {
        COUNTRY_ADDRESS_IMPORT_REQUIREMENTS_DATA
            .binary_search_by_key(&country_code, |(code, _)| code)
            .map_or(
                RequiredFieldsForAddressImport::ADDRESS_REQUIREMENTS_UNKNOWN,
                |index| COUNTRY_ADDRESS_IMPORT_REQUIREMENTS_DATA[index].1,
            )
    }

    /// `country_codes()`: all country codes of the table, in order.
    pub fn country_codes(&self) -> &'static [&'static str] {
        COUNTRY_CODES
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_sorted_and_unique() {
        assert!(COUNTRY_ADDRESS_IMPORT_REQUIREMENTS_DATA
            .windows(2)
            .all(|pair| pair[0].0 < pair[1].0));
        assert_eq!(
            COUNTRY_ADDRESS_IMPORT_REQUIREMENTS_DATA.len(),
            COUNTRY_CODES.len()
        );
    }

    #[test]
    fn country_codes_match_table() {
        let map = CountryDataMap::get_instance();
        assert_eq!(map.country_codes().len(), 252);
        assert_eq!(map.country_codes()[0], "AC");
        assert_eq!(map.country_codes()[251], "ZW");
    }

    #[test]
    fn requirements_lookup() {
        let map = CountryDataMap::get_instance();
        assert!(map.has_country_code("US"));
        assert!(!map.has_country_code("XX"));
        assert_eq!(
            map.get_required_fields_for_address_import("US"),
            RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY_STATE_ZIP
        );
        assert_eq!(
            map.get_required_fields_for_address_import("AE"),
            RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_STATE
        );
        assert_eq!(
            map.get_required_fields_for_address_import("XX"),
            RequiredFieldsForAddressImport::ADDRESS_REQUIREMENTS_UNKNOWN
        );
    }

    #[test]
    fn composite_values() {
        assert_eq!(
            RequiredFieldsForAddressImport::ADDRESS_REQUIRES_LINE1_CITY.0,
            0b1001
        );
        assert_eq!(
            RequiredFieldsForAddressImport::ADDRESS_REQUIREMENTS_UNKNOWN.0,
            0b1111
        );
        assert_eq!(
            RequiredFieldsForAddressImport::ADDRESS_REQUIRES_ZIP_AND_LINE1_OR_HOUSE_NUMBER.0,
            0b10_0100
        );
    }

    #[test]
    fn aliases() {
        let map = CountryDataMap::get_instance();
        assert!(map.has_country_code_alias("UK"));
        assert_eq!(map.get_country_code_for_alias("UK"), "GB");
        assert_eq!(map.get_country_code_for_alias("GB"), "");
        assert!(map.has_country_code("GB"));
    }
}
