// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/data_model/payments/iban.h` and
//! `iban.cc`.
//!
//! The C++ `base::StrongAlias` types of the GUID and the instrument ID are
//! plain `String` and `i64` here, inside the [`Identifier`] enum that the
//! `std::variant` was.
//!
//! The IBAN value, nickname, prefix and suffix are kept as UTF-16 code units,
//! as the C++ `std::u16string` is. Functions that need ICU take the
//! [`CardNumberIcu`] trait of `components-autofill-s5`. The upper-casing that
//! `base::i18n::ToUpper` does with ICU uses the Unicode case mapping of the
//! standard library here.
//!
//! The C++ `CHECK`s are `assert!`s, and the panics are listed in each
//! function's documentation.

use std::fmt;

use components_autofill_s1::autofill_clock::AutofillClock;
use components_autofill_s2::payments::payments_metadata::PaymentsMetadata;
use components_autofill_s2::usage_history_information::UsageHistoryInformation;
use components_autofill_s5::credit_card_number_validation::{
    strip_separators_and_normalize_digits, CardNumberIcu,
};

/// `kPrefixLength` in `iban.cc`.
const PREFIX_LENGTH: usize = 2;
/// `kSuffixLength` in `iban.cc`.
const SUFFIX_LENGTH: usize = 4;
/// `kEllipsisOneSpace` in `iban.cc`: U+2006.
const ELLIPSIS_ONE_SPACE: u16 = 0x2006;
/// `kEllipsisDotSeparator` in `payments_suggestion_generator_util.cc`: U+2022.
const ELLIPSIS_DOT_SEPARATOR: u16 = 0x2022;

/// Whether a record is a local IBAN, a server IBAN or not yet known.
/// `Iban::RecordType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordType {
    /// `kUnknown`: the object was created without an identifier.
    Unknown,
    /// `kLocalIban`: identified by a GUID.
    LocalIban,
    /// `kServerIban`: identified by an instrument ID.
    ServerIban,
}

/// The identifier of an IBAN: a GUID for local IBANs, and an instrument ID
/// for server IBANs. This is the `std::variant<Guid, InstrumentId>` of C++.
/// The derived order is the order of `std::variant`: by alternative first,
/// then by value.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Identifier {
    /// `Iban::Guid`.
    Guid(String),
    /// `Iban::InstrumentId`.
    InstrumentId(i64),
}

/// The country of an IBAN. `Iban::IbanSupportedCountry`.
#[allow(clippy::upper_case_acronyms)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum IbanSupportedCountry {
    Unsupported = 0,
    AD = 1,
    AE = 2,
    AL = 3,
    AT = 4,
    AZ = 5,
    BA = 6,
    BE = 7,
    BG = 8,
    BH = 9,
    BR = 10,
    BY = 11,
    CH = 12,
    CR = 13,
    CY = 14,
    CZ = 15,
    DE = 16,
    DK = 17,
    DO = 18,
    EE = 19,
    EG = 20,
    ES = 21,
    FI = 22,
    FO = 23,
    FR = 24,
    GB = 25,
    GE = 26,
    GI = 27,
    GL = 28,
    GR = 29,
    GT = 30,
    HR = 31,
    HU = 32,
    IE = 79,
    IL = 33,
    IQ = 34,
    IS = 35,
    IT = 36,
    JO = 37,
    KW = 38,
    KZ = 39,
    LB = 40,
    LC = 41,
    LI = 42,
    LT = 43,
    LU = 44,
    LV = 45,
    LY = 46,
    MC = 47,
    MD = 48,
    ME = 49,
    MK = 50,
    MR = 51,
    MT = 52,
    MU = 53,
    NL = 54,
    NO = 80,
    PK = 55,
    PL = 56,
    PS = 57,
    PT = 58,
    QA = 59,
    RO = 60,
    RS = 61,
    RU = 62,
    SA = 63,
    SC = 64,
    SD = 65,
    SE = 66,
    SI = 67,
    SK = 68,
    SM = 69,
    ST = 70,
    SV = 71,
    TL = 72,
    TN = 73,
    TR = 74,
    UA = 75,
    VA = 76,
    VG = 77,
    XK = 78,
}

impl IbanSupportedCountry {
    /// `Iban::IbanSupportedCountry::kMaxValue`, which is `kNO`.
    pub const MAX_VALUE: IbanSupportedCountry = IbanSupportedCountry::NO;
}

/// An IBAN, a bank account number used for payments.
///
/// `Iban` in `iban.h`.
#[derive(Clone, Debug)]
pub struct Iban {
    identifier: Identifier,
    value: Vec<u16>,
    nickname: Vec<u16>,
    record_type: RecordType,
    prefix: Vec<u16>,
    suffix: Vec<u16>,
    usage_history_information: UsageHistoryInformation,
}

impl Default for Iban {
    /// `Iban()`: the identifier is an empty GUID, which is the first
    /// alternative of the variant, and the record type is `kUnknown`.
    fn default() -> Self {
        Iban {
            identifier: Identifier::Guid(String::new()),
            value: Vec::new(),
            nickname: Vec::new(),
            record_type: RecordType::Unknown,
            prefix: Vec::new(),
            suffix: Vec::new(),
            usage_history_information: UsageHistoryInformation::default(),
        }
    }
}

impl PartialEq for Iban {
    /// `Iban::operator==`: `Compare(iban) == 0`.
    fn eq(&self, other: &Self) -> bool {
        self.compare(other) == 0
    }
}

impl Iban {
    /// `Iban::Iban(const Guid& guid)`: a local IBAN.
    pub fn from_guid(guid: impl Into<String>) -> Self {
        Iban {
            identifier: Identifier::Guid(guid.into()),
            record_type: RecordType::LocalIban,
            ..Iban::default()
        }
    }

    /// `Iban::Iban(const InstrumentId& instrument_id)`: a server IBAN.
    pub fn from_instrument_id(instrument_id: i64) -> Self {
        Iban {
            identifier: Identifier::InstrumentId(instrument_id),
            record_type: RecordType::ServerIban,
            ..Iban::default()
        }
    }

    /// `Iban::IsValid(std::u16string_view value)`: whether `value` is a valid
    /// IBAN after separators are removed and the case is changed.
    pub fn is_valid_value(icu: &dyn CardNumberIcu, value: &[u16]) -> bool {
        let stripped = strip_separators_and_normalize_digits(icu, value);
        let iban_value = to_upper_unicode(&stripped);
        let length = iban_value.len();
        if !(15..=33).contains(&length) {
            return false;
        }
        if !matches_capitalized_iban_general_pattern(&iban_value) {
            return false;
        }
        let country_code = utf16_to_utf8(iban_value.get(..2).unwrap_or(&[]));
        if !Self::is_iban_applicable_in_country(&country_code)
            || Self::get_length_of_iban_country(Self::get_iban_supported_country(&country_code))
                != length
        {
            return false;
        }
        get_remainder_of_iban_value(&iban_value) == 1
    }

    /// `Iban::GetCountryCode(const std::u16string& iban_value)`: the first
    /// two characters of `iban_value`, upper-cased and as UTF-8.
    ///
    /// # Panics
    ///
    /// If `iban_value` has fewer than two code units (`CHECK`).
    pub fn country_code_of_value(iban_value: &[u16]) -> String {
        assert!(
            iban_value.len() >= 2,
            "CHECK failed: iban_value.length() >= 2"
        );
        utf16_to_utf8(&to_upper_ascii(iban_value.get(..2).unwrap_or(&[])))
    }

    /// `Iban::IsIbanApplicableInCountry`.
    pub fn is_iban_applicable_in_country(country_code: &str) -> bool {
        Self::get_iban_supported_country(country_code) != IbanSupportedCountry::Unsupported
    }

    /// `Iban::GetIbanSupportedCountry`. Returns `Unsupported` for a code that
    /// is not in the list.
    pub fn get_iban_supported_country(country_code: &str) -> IbanSupportedCountry {
        match country_code {
            "AD" => IbanSupportedCountry::AD,
            "AE" => IbanSupportedCountry::AE,
            "AL" => IbanSupportedCountry::AL,
            "AT" => IbanSupportedCountry::AT,
            "AZ" => IbanSupportedCountry::AZ,
            "BA" => IbanSupportedCountry::BA,
            "BE" => IbanSupportedCountry::BE,
            "BG" => IbanSupportedCountry::BG,
            "BH" => IbanSupportedCountry::BH,
            "BR" => IbanSupportedCountry::BR,
            "BY" => IbanSupportedCountry::BY,
            "CH" => IbanSupportedCountry::CH,
            "CR" => IbanSupportedCountry::CR,
            "CY" => IbanSupportedCountry::CY,
            "CZ" => IbanSupportedCountry::CZ,
            "DE" => IbanSupportedCountry::DE,
            "DK" => IbanSupportedCountry::DK,
            "DO" => IbanSupportedCountry::DO,
            "EE" => IbanSupportedCountry::EE,
            "EG" => IbanSupportedCountry::EG,
            "ES" => IbanSupportedCountry::ES,
            "FI" => IbanSupportedCountry::FI,
            "FO" => IbanSupportedCountry::FO,
            "FR" => IbanSupportedCountry::FR,
            "GB" => IbanSupportedCountry::GB,
            "GE" => IbanSupportedCountry::GE,
            "GI" => IbanSupportedCountry::GI,
            "GL" => IbanSupportedCountry::GL,
            "GR" => IbanSupportedCountry::GR,
            "GT" => IbanSupportedCountry::GT,
            "HR" => IbanSupportedCountry::HR,
            "HU" => IbanSupportedCountry::HU,
            "IE" => IbanSupportedCountry::IE,
            "IL" => IbanSupportedCountry::IL,
            "IQ" => IbanSupportedCountry::IQ,
            "IS" => IbanSupportedCountry::IS,
            "IT" => IbanSupportedCountry::IT,
            "JO" => IbanSupportedCountry::JO,
            "KW" => IbanSupportedCountry::KW,
            "KZ" => IbanSupportedCountry::KZ,
            "LB" => IbanSupportedCountry::LB,
            "LC" => IbanSupportedCountry::LC,
            "LI" => IbanSupportedCountry::LI,
            "LT" => IbanSupportedCountry::LT,
            "LU" => IbanSupportedCountry::LU,
            "LV" => IbanSupportedCountry::LV,
            "LY" => IbanSupportedCountry::LY,
            "MC" => IbanSupportedCountry::MC,
            "MD" => IbanSupportedCountry::MD,
            "ME" => IbanSupportedCountry::ME,
            "MK" => IbanSupportedCountry::MK,
            "MR" => IbanSupportedCountry::MR,
            "MT" => IbanSupportedCountry::MT,
            "MU" => IbanSupportedCountry::MU,
            "NL" => IbanSupportedCountry::NL,
            "NO" => IbanSupportedCountry::NO,
            "PK" => IbanSupportedCountry::PK,
            "PL" => IbanSupportedCountry::PL,
            "PS" => IbanSupportedCountry::PS,
            "PT" => IbanSupportedCountry::PT,
            "QA" => IbanSupportedCountry::QA,
            "RO" => IbanSupportedCountry::RO,
            "RS" => IbanSupportedCountry::RS,
            "RU" => IbanSupportedCountry::RU,
            "SA" => IbanSupportedCountry::SA,
            "SC" => IbanSupportedCountry::SC,
            "SD" => IbanSupportedCountry::SD,
            "SE" => IbanSupportedCountry::SE,
            "SI" => IbanSupportedCountry::SI,
            "SK" => IbanSupportedCountry::SK,
            "SM" => IbanSupportedCountry::SM,
            "ST" => IbanSupportedCountry::ST,
            "SV" => IbanSupportedCountry::SV,
            "TL" => IbanSupportedCountry::TL,
            "TN" => IbanSupportedCountry::TN,
            "TR" => IbanSupportedCountry::TR,
            "UA" => IbanSupportedCountry::UA,
            "VA" => IbanSupportedCountry::VA,
            "VG" => IbanSupportedCountry::VG,
            "XK" => IbanSupportedCountry::XK,
            _ => IbanSupportedCountry::Unsupported,
        }
    }

    /// `Iban::GetLengthOfIbanCountry`: the length of an IBAN of `country`.
    ///
    /// For `kUnsupported` the C++ code has `NOTREACHED`. Here that case
    /// returns 0, and it is a `debug_assert!` failure.
    ///
    /// # Panics
    ///
    /// In debug builds, if `supported_country` is `Unsupported`.
    pub fn get_length_of_iban_country(supported_country: IbanSupportedCountry) -> usize {
        match supported_country {
            IbanSupportedCountry::AD => 24,
            IbanSupportedCountry::AE => 23,
            IbanSupportedCountry::AL => 28,
            IbanSupportedCountry::AT => 20,
            IbanSupportedCountry::AZ => 28,
            IbanSupportedCountry::BA => 20,
            IbanSupportedCountry::BE => 16,
            IbanSupportedCountry::BG => 22,
            IbanSupportedCountry::BH => 22,
            IbanSupportedCountry::BR => 29,
            IbanSupportedCountry::BY => 28,
            IbanSupportedCountry::CH => 21,
            IbanSupportedCountry::CR => 22,
            IbanSupportedCountry::CY => 28,
            IbanSupportedCountry::CZ => 24,
            IbanSupportedCountry::DE => 22,
            IbanSupportedCountry::DK => 18,
            IbanSupportedCountry::DO => 28,
            IbanSupportedCountry::EE => 20,
            IbanSupportedCountry::EG => 29,
            IbanSupportedCountry::ES => 24,
            IbanSupportedCountry::FI => 18,
            IbanSupportedCountry::FO => 18,
            IbanSupportedCountry::FR => 27,
            IbanSupportedCountry::GB => 22,
            IbanSupportedCountry::GE => 22,
            IbanSupportedCountry::GI => 23,
            IbanSupportedCountry::GL => 18,
            IbanSupportedCountry::GR => 27,
            IbanSupportedCountry::GT => 28,
            IbanSupportedCountry::HR => 21,
            IbanSupportedCountry::HU => 28,
            IbanSupportedCountry::IE => 22,
            IbanSupportedCountry::IL => 23,
            IbanSupportedCountry::IQ => 23,
            IbanSupportedCountry::IS => 26,
            IbanSupportedCountry::IT => 27,
            IbanSupportedCountry::JO => 30,
            IbanSupportedCountry::KW => 30,
            IbanSupportedCountry::KZ => 20,
            IbanSupportedCountry::LB => 28,
            IbanSupportedCountry::LC => 32,
            IbanSupportedCountry::LI => 21,
            IbanSupportedCountry::LT => 20,
            IbanSupportedCountry::LU => 20,
            IbanSupportedCountry::LV => 21,
            IbanSupportedCountry::LY => 25,
            IbanSupportedCountry::MC => 27,
            IbanSupportedCountry::MD => 24,
            IbanSupportedCountry::ME => 22,
            IbanSupportedCountry::MK => 19,
            IbanSupportedCountry::MR => 27,
            IbanSupportedCountry::MT => 31,
            IbanSupportedCountry::MU => 30,
            IbanSupportedCountry::NL => 18,
            IbanSupportedCountry::NO => 15,
            IbanSupportedCountry::PK => 24,
            IbanSupportedCountry::PL => 28,
            IbanSupportedCountry::PS => 29,
            IbanSupportedCountry::PT => 25,
            IbanSupportedCountry::QA => 29,
            IbanSupportedCountry::RO => 24,
            IbanSupportedCountry::RU => 33,
            IbanSupportedCountry::RS => 22,
            IbanSupportedCountry::SA => 24,
            IbanSupportedCountry::SC => 31,
            IbanSupportedCountry::SD => 18,
            IbanSupportedCountry::SE => 24,
            IbanSupportedCountry::SI => 19,
            IbanSupportedCountry::SK => 24,
            IbanSupportedCountry::SM => 27,
            IbanSupportedCountry::ST => 25,
            IbanSupportedCountry::SV => 28,
            IbanSupportedCountry::TL => 23,
            IbanSupportedCountry::TN => 24,
            IbanSupportedCountry::TR => 26,
            IbanSupportedCountry::UA => 29,
            IbanSupportedCountry::VA => 22,
            IbanSupportedCountry::VG => 24,
            IbanSupportedCountry::XK => 20,
            IbanSupportedCountry::Unsupported => {
                debug_assert!(false, "NOTREACHED: GetLengthOfIbanCountry(kUnsupported)");
                0
            }
        }
    }

    /// `Iban::GetMetadata`: the metadata of this IBAN, with its ID.
    ///
    /// # Panics
    ///
    /// If the record type is `Unknown`, or the identifier does not match the
    /// record type (`CHECK`).
    pub fn get_metadata(&self) -> PaymentsMetadata {
        assert_ne!(
            self.record_type,
            RecordType::Unknown,
            "CHECK_NE(record_type_, kUnknown)"
        );
        let mut metadata = PaymentsMetadata::from_model(&self.usage_history_information);
        metadata.id = self.metadata_id();
        metadata
    }

    /// `Iban::SetMetadata`: sets the use count and the use date when the ID of
    /// `metadata` is the ID of this IBAN. Returns whether they were set.
    pub fn set_metadata(&mut self, metadata: &PaymentsMetadata) -> bool {
        if metadata.id != self.metadata_id() {
            return false;
        }
        self.usage_history_information
            .set_use_count(metadata.use_count);
        self.usage_history_information
            .set_use_date(Some(metadata.use_date), 1);
        true
    }

    /// The ID used in the metadata: the GUID for a local IBAN, and the
    /// instrument ID otherwise.
    fn metadata_id(&self) -> String {
        if self.record_type == RecordType::LocalIban {
            self.guid().to_string()
        } else {
            self.instrument_id().to_string()
        }
    }

    /// `Iban::Compare`. Returns a negative number, zero or a positive number.
    /// Like the C++ code, a record type that differs gives 1, and the
    /// comparisons of the strings give -1 or 1 here (their sign is the same).
    pub fn compare(&self, iban: &Iban) -> i32 {
        if self.identifier < iban.identifier {
            return -1;
        }
        if self.identifier > iban.identifier {
            return 1;
        }
        let comparison = compare_units(&self.nickname, &iban.nickname);
        if comparison != 0 {
            return comparison;
        }
        let comparison = compare_units(&self.value, &iban.value);
        if comparison != 0 {
            return comparison;
        }
        let comparison = compare_units(&self.prefix, &iban.prefix);
        if comparison != 0 {
            return comparison;
        }
        let comparison = compare_units(&self.suffix, &iban.suffix);
        if comparison != 0 {
            return comparison;
        }
        if self.record_type != iban.record_type {
            return 1;
        }
        0
    }

    /// `Iban::set_identifier`.
    ///
    /// # Panics
    ///
    /// If the kind of the identifier does not match the record type (`CHECK`).
    pub fn set_identifier(&mut self, identifier: Identifier) {
        if matches!(self.identifier, Identifier::Guid(_)) {
            assert_ne!(
                self.record_type,
                RecordType::ServerIban,
                "CHECK_NE(record_type_, kServerIban)"
            );
        } else {
            assert_eq!(
                self.record_type,
                RecordType::ServerIban,
                "CHECK_EQ(record_type_, kServerIban)"
            );
        }
        self.identifier = identifier;
    }

    /// `Iban::guid`.
    ///
    /// # Panics
    ///
    /// If the identifier is not a GUID (`CHECK`).
    pub fn guid(&self) -> &str {
        match &self.identifier {
            Identifier::Guid(guid) => guid,
            Identifier::InstrumentId(_) => panic!("CHECK failed: identifier holds a GUID"),
        }
    }

    /// `Iban::instrument_id`.
    ///
    /// # Panics
    ///
    /// If the identifier is not an instrument ID (`CHECK`).
    pub fn instrument_id(&self) -> i64 {
        match &self.identifier {
            Identifier::InstrumentId(id) => *id,
            Identifier::Guid(_) => panic!("CHECK failed: identifier holds an instrument ID"),
        }
    }

    /// `Iban::value`: the normalized IBAN value, in upper case.
    pub fn value(&self) -> &[u16] {
        &self.value
    }

    /// `Iban::set_value`. Does nothing when `value` is not a valid IBAN.
    ///
    /// # Panics
    ///
    /// If the record type is `ServerIban`, or the normalized value is shorter
    /// than prefix plus suffix (`CHECK`).
    pub fn set_value(&mut self, icu: &dyn CardNumberIcu, value: &[u16]) {
        if !Self::is_valid_value(icu, value) {
            return;
        }
        assert_ne!(
            self.record_type,
            RecordType::ServerIban,
            "CHECK_NE(record_type_, kServerIban)"
        );
        let stripped = strip_separators_and_normalize_digits(icu, value);
        self.value = to_upper_ascii(&stripped);
        assert!(
            self.value.len() >= PREFIX_LENGTH + SUFFIX_LENGTH,
            "CHECK failed: value_.length() >= kPrefixLength + kSuffixLength"
        );
        let length = self.value.len();
        self.prefix = self.value.get(..PREFIX_LENGTH).unwrap_or(&[]).to_vec();
        self.suffix = self
            .value
            .get(length - SUFFIX_LENGTH..)
            .unwrap_or(&[])
            .to_vec();
    }

    /// `Iban::nickname`.
    pub fn nickname(&self) -> &[u16] {
        &self.nickname
    }

    /// `Iban::set_nickname`: tabs and line breaks become spaces, and runs of
    /// whitespace are collapsed to one space and trimmed at both ends.
    pub fn set_nickname(&mut self, nickname: &[u16]) {
        let replaced: Vec<u16> = nickname
            .iter()
            .map(|&c| {
                if matches!(c, 0x09 | 0x0A | 0x0D) {
                    0x20
                } else {
                    c
                }
            })
            .collect();
        self.nickname = collapse_whitespace(&replaced);
    }

    /// `Iban::record_type`.
    pub fn record_type(&self) -> RecordType {
        self.record_type
    }

    /// `Iban::set_record_type`.
    pub fn set_record_type(&mut self, record_type: RecordType) {
        self.record_type = record_type;
    }

    /// `Iban::prefix`.
    pub fn prefix(&self) -> &[u16] {
        &self.prefix
    }

    /// `Iban::set_prefix`: the prefix in ASCII upper case.
    ///
    /// # Panics
    ///
    /// If the record type is `LocalIban` (`CHECK`).
    pub fn set_prefix(&mut self, prefix: Vec<u16>) {
        assert_ne!(
            self.record_type,
            RecordType::LocalIban,
            "CHECK_NE(record_type_, kLocalIban)"
        );
        self.prefix = to_upper_ascii(&prefix);
    }

    /// `Iban::suffix`.
    pub fn suffix(&self) -> &[u16] {
        &self.suffix
    }

    /// `Iban::set_suffix`: the suffix in ASCII upper case.
    ///
    /// # Panics
    ///
    /// If the record type is `LocalIban` (`CHECK`).
    pub fn set_suffix(&mut self, suffix: Vec<u16>) {
        assert_ne!(
            self.record_type,
            RecordType::LocalIban,
            "CHECK_NE(record_type_, kLocalIban)"
        );
        self.suffix = to_upper_ascii(&suffix);
    }

    /// `Iban::IsValid()`: a server IBAN is always valid, and a local IBAN is
    /// valid when its value is.
    ///
    /// # Panics
    ///
    /// If the record type is `Unknown` (`CHECK`).
    pub fn is_valid(&self, icu: &dyn CardNumberIcu) -> bool {
        assert_ne!(
            self.record_type,
            RecordType::Unknown,
            "CHECK_NE(record_type_, kUnknown)"
        );
        self.record_type == RecordType::ServerIban || Self::is_valid_value(icu, &self.value)
    }

    /// `Iban::GetCountryCode()`: the country code of the prefix.
    ///
    /// # Panics
    ///
    /// If the prefix has fewer than two code units (`CHECK`).
    pub fn country_code(&self) -> String {
        assert!(
            self.prefix.len() >= 2,
            "CHECK failed: prefix_.length() >= 2"
        );
        Self::country_code_of_value(&self.prefix)
    }

    /// `Iban::RecordAndLogUse`. `log_days_since_last_use` stands for
    /// `autofill_metrics::LogDaysSinceLastIbanUse`, whose header is in no
    /// crate. It is called with this IBAN before the use is recorded.
    pub fn record_and_log_use(&mut self, log_days_since_last_use: impl FnOnce(&Iban)) {
        log_days_since_last_use(&*self);
        self.usage_history_information
            .record_use_date(AutofillClock::now());
        let count = self.usage_history_information.use_count();
        self.usage_history_information
            .set_use_count(count.wrapping_add(1));
    }

    /// `Iban::GetIdentifierStringForAutofillDisplay`.
    ///
    /// A local IBAN without a value gives an empty string. With
    /// `is_value_masked`, the result is the prefix and the suffix with dots
    /// between them. Otherwise it is the value in groups of four, with a
    /// thin space between the groups.
    ///
    /// # Panics
    ///
    /// If the record type is `ServerIban` and the value is not masked
    /// (`CHECK`).
    pub fn get_identifier_string_for_autofill_display(&self, is_value_masked: bool) -> Vec<u16> {
        if self.value.is_empty() && self.record_type == RecordType::LocalIban {
            return self.value.clone();
        }
        if is_value_masked {
            return get_obfuscated_iban(&self.prefix, &self.suffix);
        }
        assert_ne!(
            self.record_type,
            RecordType::ServerIban,
            "CHECK(record_type_ != kServerIban)"
        );
        let mut output =
            Vec::with_capacity(self.value.len() + self.value.len().saturating_sub(1) / 4);
        for (i, &c) in self.value.iter().enumerate() {
            if i % 4 == 0 && i > 0 {
                output.push(ELLIPSIS_ONE_SPACE);
            }
            output.push(c);
        }
        output
    }

    /// `Iban::MatchesPrefixAndSuffix`: whether one prefix starts with the
    /// other, and one suffix ends with the other.
    pub fn matches_prefix_and_suffix(&self, iban: &Iban) -> bool {
        let prefix_matched =
            self.prefix.starts_with(&iban.prefix) || iban.prefix.starts_with(&self.prefix);
        if !prefix_matched {
            return false;
        }
        self.suffix.ends_with(&iban.suffix) || iban.suffix.ends_with(&self.suffix)
    }

    /// `Iban::usage_history`.
    pub fn usage_history(&self) -> &UsageHistoryInformation {
        &self.usage_history_information
    }

    /// `Iban::usage_history` (the non-const overload).
    pub fn usage_history_mut(&mut self) -> &mut UsageHistoryInformation {
        &mut self.usage_history_information
    }
}

impl fmt::Display for Iban {
    /// `operator<<(std::ostream&, const Iban&)`.
    ///
    /// # Panics
    ///
    /// If the identifier does not match the record type (`CHECK`).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (id, record_type) = if self.record_type == RecordType::LocalIban {
            (self.guid().to_string(), "Local IBAN")
        } else {
            (self.instrument_id().to_string(), "Server IBAN")
        };
        write!(
            f,
            "[id: {id}, record_type: {record_type}, value: {}, prefix: {}, suffix: {}, nickname: {}]",
            utf16_to_utf8(&self.value),
            utf16_to_utf8(&self.prefix),
            utf16_to_utf8(&self.suffix),
            utf16_to_utf8(&self.nickname),
        )
    }
}

/// `GetRemainderOfIbanValue` in `iban.cc`. `stripped` is the normalized value
/// of at least four code units, made of ASCII letters and digits. The first
/// four units are moved to the end, the letters become two-digit numbers, and
/// the result is reduced modulo 97 in chunks.
fn get_remainder_of_iban_value(stripped: &[u16]) -> u32 {
    let rest = stripped.get(4..).unwrap_or(&[]);
    let head = stripped.get(..4).unwrap_or(&[]);
    let mut iban_decimal_string = String::new();
    for &c in rest.iter().chain(head.iter()) {
        if (0x41..=0x5A).contains(&c) {
            // 'A' is 10, and so on up to 'Z' is 35.
            iban_decimal_string.push_str(&(u32::from(c) - 0x41 + 10).to_string());
        } else {
            iban_decimal_string.push(char::from_u32(u32::from(c)).unwrap_or('\u{FFFD}'));
        }
    }
    let decimal = iban_decimal_string.as_str();
    let mut remainder = mod97(decimal.get(..decimal.len().min(9)).unwrap_or(""));
    let fragment = decimal.get(9.min(decimal.len())..).unwrap_or("");
    let mut i = 0;
    while i < fragment.len() {
        let end = (i + 7).min(fragment.len());
        let chunk = fragment.get(i..end).unwrap_or("");
        remainder = mod97(&format!("{remainder}{chunk}"));
        i += 7;
    }
    remainder
}

/// `mod97` of `GetRemainderOfIbanValue`. The text is at most nine digits, so
/// it fits in `u32`. The C++ `DCHECK` on the parse is not repeated.
fn mod97(text: &str) -> u32 {
    text.parse::<u32>().unwrap_or(0) % 97
}

/// `kCapitalizedIbanGeneralPattern` `^[A-Z]{2}[0-9]{2}[A-Z0-9]{11,30}$`,
/// matched by hand over UTF-16 code units. The length check in the callers
/// already keeps the length in range.
fn matches_capitalized_iban_general_pattern(value: &[u16]) -> bool {
    let length = value.len();
    if !(4 + 11..=4 + 30).contains(&length) {
        return false;
    }
    value.iter().enumerate().all(|(i, &c)| {
        let upper = (0x41..=0x5A).contains(&c);
        let digit = (0x30..=0x39).contains(&c);
        match i {
            0 | 1 => upper,
            2 | 3 => digit,
            _ => upper || digit,
        }
    })
}

/// `base::i18n::ToUpper`: the full Unicode upper-case mapping. An unpaired
/// surrogate is kept as it is.
fn to_upper_unicode(text: &[u16]) -> Vec<u16> {
    let mut out = Vec::with_capacity(text.len());
    for result in char::decode_utf16(text.iter().copied()) {
        match result {
            Ok(c) => {
                let mut buffer = [0u16; 2];
                for upper in c.to_uppercase() {
                    out.extend_from_slice(upper.encode_utf16(&mut buffer));
                }
            }
            Err(error) => out.push(error.unpaired_surrogate()),
        }
    }
    out
}

/// `base::ToUpperASCII` on UTF-16: only `a` to `z` change.
fn to_upper_ascii(text: &[u16]) -> Vec<u16> {
    text.iter()
        .map(|&c| {
            if (0x61..=0x7A).contains(&c) {
                c - 0x20
            } else {
                c
            }
        })
        .collect()
}

/// `base::CollapseWhitespace` with `trim_sequences_with_line_breaks`, for
/// text whose line breaks are already spaces: leading and trailing whitespace
/// is removed, and each run of whitespace becomes one space.
fn collapse_whitespace(text: &[u16]) -> Vec<u16> {
    let mut out: Vec<u16> = Vec::with_capacity(text.len());
    let mut pending_space = false;
    for &c in text {
        if is_whitespace_unit(c) {
            pending_space = !out.is_empty();
        } else {
            if pending_space {
                out.push(0x20);
                pending_space = false;
            }
            out.push(c);
        }
    }
    out
}

/// Whether a UTF-16 code unit is whitespace. Only the code points of
/// `char::is_whitespace` count, which are not always those of ICU.
fn is_whitespace_unit(c: u16) -> bool {
    char::from_u32(u32::from(c)).is_some_and(char::is_whitespace)
}

/// `GetObfuscatedIban(prefix, suffix)` of `payments_suggestion_generator_util.cc`.
/// That file is in no crate yet, so the function is ported here for the
/// masked display of an IBAN.
fn get_obfuscated_iban(prefix: &[u16], suffix: &[u16]) -> Vec<u16> {
    if prefix.is_empty() && suffix.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(prefix.len() + suffix.len() + 4);
    out.extend_from_slice(prefix);
    out.push(ELLIPSIS_ONE_SPACE);
    out.push(ELLIPSIS_DOT_SEPARATOR);
    out.push(ELLIPSIS_DOT_SEPARATOR);
    out.extend_from_slice(suffix);
    out
}

/// Compares two UTF-16 strings, and returns -1, 0 or 1.
fn compare_units(a: &[u16], b: &[u16]) -> i32 {
    match a.cmp(b) {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    }
}

/// `base::UTF16ToUTF8`. An unpaired surrogate becomes U+FFFD.
fn utf16_to_utf8(text: &[u16]) -> String {
    String::from_utf16_lossy(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_autofill_s1::autofill_regexes::RegexEngine;
    use components_autofill_s1::autofill_regexes::RegexPattern;
    use std::sync::Arc;

    /// The character classes that `strip_separators_and_normalize_digits`
    /// needs, for the test inputs. It is the same as the fake in the tests of
    /// `components-autofill-s5`, with the fullwidth hyphen-minus added.
    struct TestIcu;

    impl RegexEngine for TestIcu {
        fn compile(&self, _pattern: &str, _flags: u32) -> Option<Arc<dyn RegexPattern>> {
            None
        }
    }

    impl CardNumberIcu for TestIcu {
        fn has_dash_property(&self, c: u32) -> bool {
            matches!(c, 0x002D | 0x2010..=0x2015 | 0x2212 | 0xFF0D)
        }

        fn is_format_char(&self, c: u32) -> bool {
            matches!(c, 0x00AD | 0x200B | 0x200E | 0xFEFF)
        }

        fn char_digit_value(&self, c: u32) -> Option<u32> {
            match c {
                0x0030..=0x0039 => Some(c - 0x0030),
                0x0660..=0x0669 => Some(c - 0x0660),
                0xFF10..=0xFF19 => Some(c - 0xFF10),
                _ => None,
            }
        }
    }

    const ICU: TestIcu = TestIcu;

    fn u16s(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    const LOCAL_GUID: &str = "1f5e3ff8-df2a-4a5b-8b6e-1c2c4f2e7a10";
    const LOCAL_GUID_2: &str = "a3b1c9e0-7f2d-4c8e-9a1b-5d6e7f8a9b0c";

    /// `test::GetLocalIban()`: `kIbanValue` and its nickname.
    fn local_iban() -> Iban {
        let mut iban = Iban::from_guid(LOCAL_GUID);
        iban.set_value(&ICU, &u16s("FR76 3000 6000 0112 3456 7890 189"));
        iban.set_nickname(&u16s("Nickname for Iban"));
        iban
    }

    /// `test::GetLocalIban2()`: `kIbanValue_1` and its nickname.
    fn local_iban_2() -> Iban {
        let mut iban = Iban::from_guid(LOCAL_GUID_2);
        iban.set_value(&ICU, &u16s("CH56 0483 5012 3456 7800 9"));
        iban.set_nickname(&u16s("My doctor's IBAN"));
        iban
    }

    /// The human-readable form of `GetIdentifierStringForAutofillDisplay`,
    /// with the thin space and the bullet replaced as in the C++ tests.
    fn human_readable(iban: &Iban, is_value_masked: bool) -> String {
        let text = iban.get_identifier_string_for_autofill_display(is_value_masked);
        let text = utf16_to_utf8(&text);
        text.replace('\u{2006}', " ").replace('\u{2022}', "*")
    }

    fn set_prefix_and_suffix(iban: &mut Iban, prefix: &str, suffix: &str) {
        iban.set_prefix(u16s(prefix));
        iban.set_suffix(u16s(suffix));
    }

    #[test]
    fn assignment_operator() {
        let iban_0 = local_iban();
        let mut iban_1 = local_iban_2();
        iban_1.clone_from(&iban_0);
        assert_eq!(iban_0, iban_1);
    }

    #[test]
    fn construct_local_iban() {
        let local_iban = Iban::from_guid(LOCAL_GUID);
        assert_eq!(local_iban.record_type(), RecordType::LocalIban);
        assert_eq!(LOCAL_GUID, local_iban.guid());
    }

    #[test]
    fn construct_server_iban() {
        let server_iban = Iban::from_instrument_id(1234567);
        assert_eq!(server_iban.record_type(), RecordType::ServerIban);
        assert_eq!(server_iban.instrument_id(), 1234567);
    }

    #[test]
    fn get_metadata() {
        let mut local_iban = local_iban();
        local_iban.usage_history_mut().set_use_count(2);
        local_iban
            .usage_history_mut()
            .set_use_date(Some(chromium_base::time::Time::from_time_t(25)), 1);
        let local_metadata = local_iban.get_metadata();
        assert_eq!(local_iban.guid(), local_metadata.id);
        assert_eq!(
            local_iban.usage_history().use_count(),
            local_metadata.use_count
        );
        assert_eq!(
            local_iban.usage_history().use_date(),
            local_metadata.use_date
        );
    }

    #[test]
    fn set_nickname() {
        let mut iban = Iban::default();
        let cases = [
            ("My doctor's IBAN", "My doctor's IBAN"),
            ("  My doctor's IBAN  ", "My doctor's IBAN"),
            ("\r\n My doctor's\nIBAN \r\n", "My doctor's IBAN"),
            (" \tMy doctor's\t IBAN\t ", "My doctor's IBAN"),
            ("\n\t My doctor's \tIBAN \n \r\n", "My doctor's IBAN"),
            ("\n\t My doctor's    \tIBAN \n \r\n", "My doctor's IBAN"),
        ];
        for (input, expected) in cases {
            iban.set_nickname(&u16s(input));
            assert_eq!(iban.nickname(), u16s(expected).as_slice());
        }
    }

    #[test]
    fn set_value_capitalization() {
        let mut iban = Iban::default();
        iban.set_value(&ICU, &u16s("be71096123456769"));
        assert_eq!(iban.value(), u16s("BE71096123456769").as_slice());
        assert_eq!(iban.prefix(), u16s("BE").as_slice());
        assert_eq!(iban.suffix(), u16s("6769").as_slice());

        iban.set_value(&ICU, &u16s("Br1500000000000010932840814P2"));
        assert_eq!(
            iban.value(),
            u16s("BR1500000000000010932840814P2").as_slice()
        );
        assert_eq!(iban.prefix(), u16s("BR").as_slice());
        assert_eq!(iban.suffix(), u16s("14P2").as_slice());

        iban.set_value(&ICU, &u16s("fR7630006000011234567890189"));
        assert_eq!(iban.value(), u16s("FR7630006000011234567890189").as_slice());
        assert_eq!(iban.prefix(), u16s("FR").as_slice());
        assert_eq!(iban.suffix(), u16s("0189").as_slice());
    }

    #[test]
    fn set_prefix_and_suffix_capitalization() {
        let mut iban = Iban::default();
        set_prefix_and_suffix(&mut iban, "be", "14p2");
        assert_eq!(iban.prefix(), u16s("BE").as_slice());
        assert_eq!(iban.suffix(), u16s("14P2").as_slice());
        set_prefix_and_suffix(&mut iban, "Be", "14p2");
        assert_eq!(iban.prefix(), u16s("BE").as_slice());
        assert_eq!(iban.suffix(), u16s("14P2").as_slice());
    }

    #[test]
    fn set_value() {
        let mut iban = Iban::default();
        let cases = [
            "DE91 1000 0000 0123 4567 89",
            "DE911000      00000123 4567 89",
            "  DE91100000000123 4567 89",
            "DE91100000000123 4567 89   ",
            "DE91-1000-0000-0123-4567-89",
            "DE91.1000.0000.0123.4567.89",
        ];
        for input in cases {
            iban.set_value(&ICU, &u16s(input));
            assert_eq!(iban.value(), u16s("DE91100000000123456789").as_slice());
        }
    }

    #[test]
    fn value_prefix_and_suffix() {
        let mut iban = Iban::default();
        iban.set_value(&ICU, &u16s("DE91100000000123456789"));
        assert_eq!(iban.value(), u16s("DE91100000000123456789").as_slice());
        assert_eq!(iban.prefix(), u16s("DE").as_slice());
        assert_eq!(iban.suffix(), u16s("6789").as_slice());
        iban.set_value(&ICU, &u16s("CH5604835012345678009"));
        assert_eq!(iban.value(), u16s("CH5604835012345678009").as_slice());
        assert_eq!(iban.prefix(), u16s("CH").as_slice());
        assert_eq!(iban.suffix(), u16s("8009").as_slice());
    }

    #[test]
    fn invalid_value_prefix_and_suffix() {
        let mut iban = Iban::default();
        iban.set_value(&ICU, &u16s("DE1234567"));
        assert!(iban.value().is_empty());
        assert!(iban.prefix().is_empty());
        assert!(iban.suffix().is_empty());
        iban.set_value(&ICU, &[]);
        assert!(iban.value().is_empty());
        assert!(iban.prefix().is_empty());
        assert!(iban.suffix().is_empty());
    }

    #[test]
    fn set_raw_data() {
        let mut iban = Iban::default();
        iban.set_value(&ICU, &u16s("DE91 1000 0000 0123 4567 89"));
        assert_eq!(iban.value(), u16s("DE91100000000123456789").as_slice());
    }

    #[test]
    fn get_user_facing_value_local_iban() {
        let mut iban = Iban::from_guid(LOCAL_GUID);
        assert_eq!(human_readable(&iban, true), "");
        iban.set_value(&ICU, &u16s("CH5604835012345678009"));
        assert_eq!(human_readable(&iban, true), "CH **8009");
        assert_eq!(human_readable(&iban, false), "CH56 0483 5012 3456 7800 9");
        iban.set_value(&ICU, &u16s("DE91100000000123456789"));
        assert_eq!(human_readable(&iban, true), "DE **6789");
        assert_eq!(human_readable(&iban, false), "DE91 1000 0000 0123 4567 89");
        iban.set_value(&ICU, &u16s("GR9608100010000001234567890"));
        assert_eq!(human_readable(&iban, true), "GR **7890");
        assert_eq!(
            human_readable(&iban, false),
            "GR96 0810 0010 0000 0123 4567 890"
        );
        iban.set_value(&ICU, &u16s("PK70BANK0000123456789000"));
        assert_eq!(human_readable(&iban, true), "PK **9000");
        assert_eq!(
            human_readable(&iban, false),
            "PK70 BANK 0000 1234 5678 9000"
        );
    }

    #[test]
    #[should_panic]
    fn get_user_facing_value_server_iban_unmask_not_allowed() {
        let mut server_iban = Iban::from_instrument_id(1234567);
        set_prefix_and_suffix(&mut server_iban, "FR76", "0189");
        server_iban.get_identifier_string_for_autofill_display(false);
    }

    #[test]
    fn get_user_facing_value_server_iban_regular_prefix_and_suffix() {
        let mut server_iban = Iban::from_instrument_id(1234567);
        set_prefix_and_suffix(&mut server_iban, "FR", "0189");
        assert_eq!(human_readable(&server_iban, true), "FR **0189");
    }

    #[test]
    fn get_user_facing_value_server_iban_empty_prefix() {
        let mut server_iban = Iban::from_instrument_id(1234567);
        set_prefix_and_suffix(&mut server_iban, "", "0189");
        assert_eq!(human_readable(&server_iban, true), " **0189");
    }

    #[test]
    fn get_user_facing_value_server_iban_empty_suffix() {
        let mut server_iban = Iban::from_instrument_id(1234567);
        set_prefix_and_suffix(&mut server_iban, "FR", "");
        assert_eq!(human_readable(&server_iban, true), "FR **");
    }

    #[test]
    fn get_user_facing_value_server_iban_other_length_of_prefix_and_suffix() {
        let mut server_iban = Iban::from_instrument_id(1234567);
        set_prefix_and_suffix(&mut server_iban, "FR7", "10189");
        assert_eq!(human_readable(&server_iban, true), "FR7 **10189");
    }

    #[test]
    fn validate_iban_value_validate_on_length() {
        assert!(!Iban::is_valid_value(&ICU, &[]));
        assert!(!Iban::is_valid_value(&ICU, &u16s("AL1212341234123")));
        assert!(!Iban::is_valid_value(
            &ICU,
            &u16s("AL121234123412341234123412341234123")
        ));
        assert!(Iban::is_valid_value(&ICU, &u16s("BE71096123456769")));
        assert!(Iban::is_valid_value(
            &ICU,
            &u16s("RU0204452560040702810412345678901")
        ));
    }

    #[test]
    fn validate_iban_value_modulo_on_value() {
        assert!(Iban::is_valid_value(
            &ICU,
            &u16s("GB82 WEST 1234 5698 7654 32")
        ));
        assert!(!Iban::is_valid_value(
            &ICU,
            &u16s("GB83 WEST 1234 5698 7654 32")
        ));
        assert!(!Iban::is_valid_value(
            &ICU,
            &u16s("AL36202111090000000001234567")
        ));
        assert!(!Iban::is_valid_value(
            &ICU,
            &u16s("DO21ACAU00000000000123456789")
        ));
    }

    #[test]
    fn validate_iban_value_value_with_character() {
        assert!(Iban::is_valid_value(
            &ICU,
            &u16s("KW81CB   KU00000000000   01234560101")
        ));
        assert!(Iban::is_valid_value(
            &ICU,
            &u16s("KW81CBKU00000000000\t01234560101")
        ));
        assert!(Iban::is_valid_value(
            &ICU,
            &u16s("KW81CBKU00000000000\r01234560101")
        ));
        assert!(Iban::is_valid_value(
            &ICU,
            &u16s("KW81CBKU00000000000\n01234560101")
        ));
        assert!(!Iban::is_valid_value(
            &ICU,
            &u16s("KW81CBKU00000000000*01234560101")
        ));
        assert!(!Iban::is_valid_value(
            &ICU,
            &u16s("KW81CBKU000000#0000001234560101")
        ));
        assert!(Iban::is_valid_value(
            &ICU,
            &u16s("KW81CBKU000-0000000001234560101")
        ));
        assert!(Iban::is_valid_value(
            &ICU,
            &u16s("KW81.CBKU.0000.0000.0000.1234.5601.01")
        ));
        assert!(Iban::is_valid_value(
            &ICU,
            &u16s("DE91-1000-0000-0123-4567-89")
        ));
        assert!(Iban::is_valid_value(
            &ICU,
            &u16s("DE91.1000.0000.0123.4567.89")
        ));
        assert!(Iban::is_valid_value(
            &ICU,
            &u16s("\u{200E}DE89 3704 0044 0532 0130 00")
        ));
        assert!(Iban::is_valid_value(
            &ICU,
            &u16s("DE89\u{200B}3704\u{200B}0044\u{200B}0532\u{200B}0130\u{200B}00")
        ));
        assert!(Iban::is_valid_value(
            &ICU,
            &u16s("DE91\u{2013}1000\u{2014}0000\u{2212}0123\u{FF0D}4567-89")
        ));
    }

    #[test]
    fn validate_iban_value_validate_on_regex_and_country() {
        assert!(Iban::is_valid_value(
            &ICU,
            &u16s("KW81CBKU0000000000001234560101")
        ));
        assert!(Iban::is_valid_value(
            &ICU,
            &u16s("Kw81CBKU0000000000001234560101")
        ));
        assert!(!Iban::is_valid_value(
            &ICU,
            &u16s("KWA1CBKU0000000000001234560101")
        ));
        assert!(!Iban::is_valid_value(&ICU, &u16s("KW1600000000000000000")));
        let valid = [
            "KZ58125KZT1234567890",
            "RO49AAAA1B31007593840000",
            "LC09HEMM000000000000000123456789",
            "MT84MALT011000012345MTLCAST001S",
            "SC18SSCB11010000000000001497USD",
            "MD24AG000225100013104168",
            "BH67BMAG00001299123456",
            "LI21088100002324013AA",
            "FR1420041010050500013M02606",
            "LB62099900000001001901229114",
            "NO9386011117947",
        ];
        for value in valid {
            assert!(Iban::is_valid_value(&ICU, &u16s(value)), "{value}");
        }
        assert!(!Iban::is_valid_value(
            &ICU,
            &u16s("XXA1CBKU0000000000001234560101")
        ));
    }

    #[test]
    fn get_country_code() {
        let mut iban = Iban::default();
        iban.set_value(&ICU, &u16s("ch5604835012345678009"));
        assert_eq!(Iban::country_code_of_value(iban.value()), "CH");
        assert_eq!(iban.country_code(), "CH");
    }

    #[test]
    fn is_iban_applicable_in_country() {
        assert!(Iban::is_iban_applicable_in_country("KW"));
        assert!(!Iban::is_iban_applicable_in_country("AB"));
    }

    #[test]
    fn get_iban_supported_country() {
        assert_eq!(
            Iban::get_iban_supported_country("KW"),
            IbanSupportedCountry::KW
        );
        assert_eq!(
            Iban::get_iban_supported_country("AB"),
            IbanSupportedCountry::Unsupported
        );
    }

    #[test]
    fn matches_prefix_and_suffix_prefix() {
        let suffix = "0189";
        let mut iban_1 = Iban::default();
        let mut iban_2 = Iban::default();
        set_prefix_and_suffix(&mut iban_1, "FR76", suffix);
        set_prefix_and_suffix(&mut iban_2, "FR75", suffix);
        assert!(!iban_1.matches_prefix_and_suffix(&iban_2));
        assert!(!iban_2.matches_prefix_and_suffix(&iban_1));
        iban_2 = iban_1.clone();
        assert!(iban_1.matches_prefix_and_suffix(&iban_2));
        assert!(iban_2.matches_prefix_and_suffix(&iban_1));
        set_prefix_and_suffix(&mut iban_2, "FR7", suffix);
        assert!(iban_1.matches_prefix_and_suffix(&iban_2));
        assert!(iban_2.matches_prefix_and_suffix(&iban_1));
        set_prefix_and_suffix(&mut iban_2, "FR765", suffix);
        assert!(iban_1.matches_prefix_and_suffix(&iban_2));
        assert!(iban_2.matches_prefix_and_suffix(&iban_1));
    }

    #[test]
    fn matches_prefix_and_suffix_suffix() {
        let prefix = "FR76";
        let mut iban_1 = Iban::default();
        let mut iban_2 = Iban::default();
        set_prefix_and_suffix(&mut iban_1, prefix, "0189");
        set_prefix_and_suffix(&mut iban_2, prefix, "1189");
        assert!(!iban_1.matches_prefix_and_suffix(&iban_2));
        assert!(!iban_2.matches_prefix_and_suffix(&iban_1));
        iban_2 = iban_1.clone();
        assert!(iban_1.matches_prefix_and_suffix(&iban_2));
        assert!(iban_2.matches_prefix_and_suffix(&iban_1));
        set_prefix_and_suffix(&mut iban_2, prefix, "189");
        assert!(iban_1.matches_prefix_and_suffix(&iban_2));
        assert!(iban_2.matches_prefix_and_suffix(&iban_1));
        set_prefix_and_suffix(&mut iban_2, prefix, "00189");
        assert!(iban_1.matches_prefix_and_suffix(&iban_2));
        assert!(iban_2.matches_prefix_and_suffix(&iban_1));
    }

    #[test]
    fn matches_prefix_and_suffix_across_types() {
        let local_iban = {
            let mut iban = Iban::from_guid(LOCAL_GUID);
            iban.set_value(&ICU, &u16s("CH56 0483 5012 3456 7800 9"));
            iban
        };
        let mut server_iban = Iban::from_instrument_id(1234567);
        set_prefix_and_suffix(&mut server_iban, "CH", "8009");
        assert!(local_iban.matches_prefix_and_suffix(&server_iban));
        assert!(server_iban.matches_prefix_and_suffix(&local_iban));
        // The second server IBAN of the C++ test has the prefix BE71 and the
        // suffix 8676.
        let mut server_iban_2 = Iban::from_instrument_id(1234568);
        set_prefix_and_suffix(&mut server_iban_2, "BE71", "8676");
        assert!(!local_iban.matches_prefix_and_suffix(&server_iban_2));
        assert!(!server_iban_2.matches_prefix_and_suffix(&local_iban));
    }
}
