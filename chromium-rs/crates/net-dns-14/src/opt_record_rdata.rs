// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! OPT record rdata, ported from `net/dns/opt_record_rdata.{h,cc}`.
//!
//! OPT record format (https://tools.ietf.org/html/rfc6891): the rdata is a
//! list of options. Each option is a 2-byte code, a 2-byte length, and the
//! option data, all in network byte order.

use std::any::Any;

use chromium_base::bytes::Reader;
use chromium_base::feature::{Feature, FeatureList};
use chromium_base::value::Value;

use crate::dns_protocol::{EDNS_EXTENDED_DNS_ERROR, EDNS_PADDING, TYPE_OPT};
use crate::record_rdata::{KnownRecordRdata, RecordRdata};

/// `net::features::kUseStructuredDnsErrors`. Its C++ default is disabled.
pub const USE_STRUCTURED_DNS_ERRORS: Feature = Feature {
    name: "UseStructuredDnsErrors",
    enabled_by_default: false,
};

/// Size of an option header: code and length. C++ `Opt::kHeaderSize`.
pub const OPT_HEADER_SIZE: usize = 4;

/// Option codes that have their own type. Unknown options cannot use these.
const OPTS_WITH_DEDICATED_CLASSES: [u16; 2] = [EDNS_PADDING, EDNS_EXTENDED_DNS_ERROR];

/// One option in an OPT record. C++ `OptRecordRdata::Opt` and its subclasses.
#[derive(Clone, Debug)]
pub enum Opt {
    Ede(EdeOpt),
    Padding(PaddingOpt),
    Unknown(UnknownOpt),
}

impl Opt {
    /// The option code. C++ `GetCode()`.
    pub fn code(&self) -> u16 {
        match self {
            Opt::Ede(_) => EDNS_EXTENDED_DNS_ERROR,
            Opt::Padding(_) => EDNS_PADDING,
            Opt::Unknown(opt) => opt.code,
        }
    }

    /// The option data, without the header.
    pub fn data(&self) -> &[u8] {
        match self {
            Opt::Ede(opt) => opt.data(),
            Opt::Padding(opt) => opt.data(),
            Opt::Unknown(opt) => opt.data(),
        }
    }
}

/// Two options are equal when their codes and data are equal. The C++ code
/// does the same, so it does not compare the subclass.
impl PartialEq for Opt {
    fn eq(&self, other: &Opt) -> bool {
        self.code() == other.code() && self.data() == other.data()
    }
}

/// Metadata for Filtering Details (db/id) from
/// https://datatracker.ietf.org/doc/draft-nottingham-public-resolver-errors/02/
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FilteringDetails {
    /// "db": Filtering Database Operator ID.
    pub database_operator_id: String,
    /// "id": Filtering Incident ID.
    pub incident_id: String,
}

/// The errors defined by the IANA registry. Values match the wire values,
/// from 0 to 27. Any other value is `UnrecognizedErrorCode`, which is not in
/// RFC 8914.
/// https://www.iana.org/assignments/dns-parameters/dns-parameters.xhtml#extended-dns-error-codes
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdeInfoCode {
    OtherError,
    UnsupportedDnskeyAlgorithm,
    UnsupportedDsDigestType,
    StaleAnswer,
    ForgedAnswer,
    DnssecIndeterminate,
    DnssecBogus,
    SignatureExpired,
    SignatureNotYetValid,
    DnskeyMissing,
    RrsigsMissing,
    NoZoneKeyBitSet,
    NsecMissing,
    CachedError,
    NotReady,
    Blocked,
    Censored,
    Filtered,
    Prohibited,
    StaleNxdomainAnswer,
    NotAuthoritative,
    NotSupported,
    NoReachableAuthority,
    NetworkError,
    InvalidData,
    SignatureExpiredBeforeValid,
    TooEarly,
    UnsupportedNsec3IterationsValue,
    /// Not defined by RFC 8914. Used when the code does not match an RFC code.
    UnrecognizedErrorCode,
}

impl EdeInfoCode {
    /// Convert a wire value to an `EdeInfoCode`. C++
    /// `EdeOpt::GetEnumFromInfoCode(uint16_t)`.
    pub fn from_info_code(info_code: u16) -> EdeInfoCode {
        use EdeInfoCode::*;
        match info_code {
            0 => OtherError,
            1 => UnsupportedDnskeyAlgorithm,
            2 => UnsupportedDsDigestType,
            3 => StaleAnswer,
            4 => ForgedAnswer,
            5 => DnssecIndeterminate,
            6 => DnssecBogus,
            7 => SignatureExpired,
            8 => SignatureNotYetValid,
            9 => DnskeyMissing,
            10 => RrsigsMissing,
            11 => NoZoneKeyBitSet,
            12 => NsecMissing,
            13 => CachedError,
            14 => NotReady,
            15 => Blocked,
            16 => Censored,
            17 => Filtered,
            18 => Prohibited,
            19 => StaleNxdomainAnswer,
            20 => NotAuthoritative,
            21 => NotSupported,
            22 => NoReachableAuthority,
            23 => NetworkError,
            24 => InvalidData,
            25 => SignatureExpiredBeforeValid,
            26 => TooEarly,
            27 => UnsupportedNsec3IterationsValue,
            _ => UnrecognizedErrorCode,
        }
    }
}

/// Extended DNS Error option (RFC 8914). C++ `OptRecordRdata::EdeOpt`.
#[derive(Clone, Debug)]
pub struct EdeOpt {
    /// The serialized option data: the info code, then the extra text.
    data: Vec<u8>,
    info_code: u16,
    extra_text: String,
    filtering_details: Vec<FilteringDetails>,
}

impl EdeOpt {
    /// Creates an EDE option. The C++ code checks that `extra_text` is UTF-8,
    /// which is always true for a Rust `String`.
    pub fn new(info_code: u16, extra_text: String) -> Self {
        let mut data = Vec::with_capacity(2 + extra_text.len());
        data.extend_from_slice(&info_code.to_be_bytes());
        data.extend_from_slice(extra_text.as_bytes());
        Self {
            data,
            info_code,
            extra_text,
            filtering_details: Vec::new(),
        }
    }

    /// Parses an EDE option from `data`. Returns `None` on failure. Filtering
    /// details are only parsed when `features` enables
    /// `USE_STRUCTURED_DNS_ERRORS`.
    pub fn create(data: &[u8], features: &FeatureList) -> Option<EdeOpt> {
        // The size must be at least 2: the info code, then optional extra text.
        let mut reader = Reader::new(data);
        let info_code = reader.u16_be()?;
        let extra_text = reader.read(reader.remaining().len())?;
        let extra_text = std::str::from_utf8(extra_text).ok()?;

        let mut ede = EdeOpt::new(info_code, extra_text.to_owned());
        if features.is_enabled(&USE_STRUCTURED_DNS_ERRORS) {
            ede.filtering_details = parse_filtering_details(&ede.extra_text);
        }
        Some(ede)
    }

    /// An EDE option for a query that asks for Structured DNS Errors.
    pub fn create_structured_errors_request() -> EdeOpt {
        EdeOpt::new(EdeInfoCode::OtherError as u16, String::new())
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub fn info_code(&self) -> u16 {
        self.info_code
    }

    pub fn extra_text(&self) -> &str {
        &self.extra_text
    }

    pub fn get_enum_from_info_code(&self) -> EdeInfoCode {
        EdeInfoCode::from_info_code(self.info_code)
    }

    pub fn filtering_details(&self) -> &[FilteringDetails] {
        &self.filtering_details
    }
}

/// Parses the filtering details (`db` and `id` from `fdbs`) from the EDE extra
/// text. Returns nothing if the text is not a JSON object with an `fdbs` list.
/// Entries that are not objects, or that lack `db` or `id` strings, are
/// skipped.
fn parse_filtering_details(json: &str) -> Vec<FilteringDetails> {
    let Some(value) = Value::from_json(json) else {
        return Vec::new();
    };
    // The C++ JSON reader fails on Unicode non-characters, so the whole text is
    // rejected. The chromium-base reader accepts them, so they are checked here.
    if contains_noncharacter(&value) {
        return Vec::new();
    }
    let Some(dict) = value.as_dict() else {
        return Vec::new();
    };
    let Some(dbs) = dict.get("fdbs").and_then(Value::as_list) else {
        return Vec::new();
    };

    let mut filtering_details = Vec::new();
    for fdb in dbs {
        let Some(entry) = fdb.as_dict() else {
            continue;
        };
        let db = entry.get("db").and_then(Value::as_str);
        let id = entry.get("id").and_then(Value::as_str);
        if let (Some(db), Some(id)) = (db, id) {
            filtering_details.push(FilteringDetails {
                database_operator_id: db.to_owned(),
                incident_id: id.to_owned(),
            });
        }
    }
    filtering_details
}

/// True if `c` is a Unicode non-character: U+FDD0 to U+FDEF, or U+FFFE and
/// U+FFFF in any plane.
fn is_noncharacter(c: char) -> bool {
    matches!(c as u32, 0xFDD0..=0xFDEF) || (c as u32 & 0xFFFE) == 0xFFFE
}

/// True if any string in `value`, including dictionary keys, has a non-character.
fn contains_noncharacter(value: &Value) -> bool {
    match value {
        Value::String(text) => text.chars().any(is_noncharacter),
        Value::List(list) => list.iter().any(contains_noncharacter),
        Value::Dict(dict) => dict
            .iter()
            .any(|(key, value)| key.chars().any(is_noncharacter) || contains_noncharacter(value)),
        Value::Null | Value::Bool(_) | Value::Int(_) | Value::Double(_) => false,
    }
}

/// Padding option (RFC 7830). C++ `OptRecordRdata::PaddingOpt`.
#[derive(Clone, Debug)]
pub struct PaddingOpt {
    data: Vec<u8>,
}

impl PaddingOpt {
    /// Creates a padding option with the given padding bytes.
    pub fn new(padding: &[u8]) -> Self {
        Self {
            data: padding.to_vec(),
        }
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// Creates a padding option of `padding_len` zero bytes. This is the length
    /// of the data only. The caller must add `OPT_HEADER_SIZE` for the header.
    pub fn with_len(padding_len: u16) -> Self {
        Self {
            data: vec![0; usize::from(padding_len)],
        }
    }
}

/// An option with no dedicated type. C++ `OptRecordRdata::UnknownOpt`.
#[derive(Clone, Debug)]
pub struct UnknownOpt {
    code: u16,
    data: Vec<u8>,
}

impl UnknownOpt {
    /// Creates an unknown option. Returns `None` if `code` has a dedicated type,
    /// because the C++ code's `CHECK` would fail. The C++ `CreateForTesting` is
    /// for tests only, and this crate does not check `CHECK_IS_TEST`.
    pub fn create_for_testing(code: u16, data: &[u8]) -> Option<UnknownOpt> {
        if OPTS_WITH_DEDICATED_CLASSES.contains(&code) {
            return None;
        }
        Some(Self::unchecked(code, data))
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// Callers must not pass a code that has a dedicated type.
    fn unchecked(code: u16, data: &[u8]) -> UnknownOpt {
        UnknownOpt {
            code,
            data: data.to_vec(),
        }
    }
}

/// OPT record rdata. C++ `OptRecordRdata`.
#[derive(Clone, Debug, Default)]
pub struct OptRecordRdata {
    /// Sorted by option code. Options with the same code keep insertion order.
    /// This is the same order as the C++ `std::multimap`.
    opts: Vec<Opt>,
    /// The raw rdata, as it was parsed or as it was built with `add_opt`.
    buf: Vec<u8>,
}

impl KnownRecordRdata for OptRecordRdata {
    const TYPE: u16 = TYPE_OPT;
}

impl PartialEq for OptRecordRdata {
    /// Compares the raw buffers. The order of options is part of the buffer,
    /// so two records with the same options in another order are not equal.
    fn eq(&self, other: &OptRecordRdata) -> bool {
        self.buf == other.buf
    }
}

impl RecordRdata for OptRecordRdata {
    fn is_equal(&self, other: &dyn RecordRdata) -> bool {
        if other.rtype() != self.rtype() {
            return false;
        }
        other
            .as_any()
            .downcast_ref::<OptRecordRdata>()
            .is_some_and(|other| other.buf == self.buf)
    }

    fn rtype(&self) -> u16 {
        TYPE_OPT
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl OptRecordRdata {
    /// Parses OPT rdata. Returns `None` if any option is malformed. `features`
    /// controls EDE filtering details.
    pub fn create(data: &[u8], features: &FeatureList) -> Option<OptRecordRdata> {
        let mut rdata = OptRecordRdata {
            opts: Vec::new(),
            buf: data.to_vec(),
        };

        let mut reader = Reader::new(data);
        while !reader.remaining().is_empty() {
            let opt_code = reader.u16_be()?;
            let opt_data_size = reader.u16_be()?;
            let opt_data = reader.read(usize::from(opt_data_size))?;

            // Options with a dedicated type are parsed as that type. Other codes
            // keep their data, unparsed.
            let opt = match opt_code {
                EDNS_PADDING => Opt::Padding(PaddingOpt::new(opt_data)),
                EDNS_EXTENDED_DNS_ERROR => Opt::Ede(EdeOpt::create(opt_data, features)?),
                _ => Opt::Unknown(UnknownOpt::unchecked(opt_code, opt_data)),
            };
            rdata.insert_sorted(opt);
        }
        Some(rdata)
    }

    /// Returns the raw rdata buffer.
    pub fn buf(&self) -> &[u8] {
        &self.buf
    }

    /// All options, in the order of `get_opts`.
    pub fn opts(&self) -> &[Opt] {
        &self.opts
    }

    /// Adds an option, and appends it to the raw buffer.
    pub fn add_opt(&mut self, opt: Opt) {
        let opt_data = opt.data();

        // The C++ code writes the length with `WriteU16BigEndian`, which takes a
        // `uint16_t`. A longer option is truncated the same way here.
        #[allow(clippy::cast_possible_truncation)]
        let length = opt_data.len() as u16;
        self.buf.extend_from_slice(&opt.code().to_be_bytes());
        self.buf.extend_from_slice(&length.to_be_bytes());
        self.buf.extend_from_slice(opt_data);

        self.insert_sorted(opt);
    }

    /// Returns true if an option with `opt_code` is present.
    pub fn contains_opt_code(&self, opt_code: u16) -> bool {
        self.opts.iter().any(|opt| opt.code() == opt_code)
    }

    /// The number of options.
    pub fn opt_count(&self) -> usize {
        self.opts.len()
    }

    /// Returns all options sorted by option code. Ties keep insertion order.
    pub fn get_opts(&self) -> Vec<&Opt> {
        self.opts.iter().collect()
    }

    /// Returns all EDE options in insertion order.
    pub fn get_ede_opts(&self) -> Vec<&EdeOpt> {
        self.opts
            .iter()
            .filter_map(|opt| match opt {
                Opt::Ede(ede) => Some(ede),
                _ => None,
            })
            .collect()
    }

    /// Returns all padding options in insertion order.
    pub fn get_padding_opts(&self) -> Vec<&PaddingOpt> {
        self.opts
            .iter()
            .filter_map(|opt| match opt {
                Opt::Padding(padding) => Some(padding),
                _ => None,
            })
            .collect()
    }

    /// Inserts after any option with the same code. This is the same as
    /// `std::multimap::emplace`.
    fn insert_sorted(&mut self, opt: Opt) {
        let code = opt.code();
        let position = self
            .opts
            .partition_point(|existing| existing.code() <= code);
        self.opts.insert(position, opt);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn features_enabled() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&USE_STRUCTURED_DNS_ERRORS, true);
        features
    }

    fn unknown(code: u16, data: &[u8]) -> Opt {
        Opt::Unknown(UnknownOpt::create_for_testing(code, data).expect("not dedicated"))
    }

    /// An OPT rdata holding one EDE option with `json` as its extra text.
    fn ede_json_rdata(json: &[u8]) -> Vec<u8> {
        let mut rdata = vec![0x00, 0x0F, 0x00, (2 + json.len()) as u8, 0x00, 0x0F];
        rdata.extend_from_slice(json);
        rdata
    }

    #[test]
    fn parse_opt_record() {
        // This is just the rdata portion of an OPT record, rather than a complete
        // record.
        let rdata = [
            0x00, 0x01, // First OPT: code
            0x00, 0x02, // OPT data size
            0xDE, 0xAD, // OPT data
            0x00, 0xFF, // Second OPT: code
            0x00, 0x04, // OPT data size
            0xDE, 0xAD, 0xBE, 0xEF, // OPT data
        ];
        let rdata_obj = OptRecordRdata::create(&rdata, &FeatureList::default()).expect("parses");
        assert_eq!(rdata_obj.opt_count(), 2);
        assert!(rdata_obj.contains_opt_code(1));
        assert!(!rdata_obj.contains_opt_code(30));

        let opt0 = unknown(1, &[0xde, 0xad]);
        let opt1 = unknown(255, &[0xde, 0xad, 0xbe, 0xef]);
        assert_eq!(*rdata_obj.get_opts()[0], opt0);
        assert_eq!(*rdata_obj.get_opts()[1], opt1);
    }

    #[test]
    fn parse_opt_record_with_shorter_size_than_data() {
        let rdata = [
            0x00, 0xFF, // OPT code
            0x00, 0x02, // OPT data size (incorrect, should be 4)
            0xDE, 0xAD, 0xBE, 0xEF, // OPT data
        ];
        assert!(OptRecordRdata::create(&rdata, &FeatureList::default()).is_none());
    }

    #[test]
    fn parse_opt_record_with_longer_size_than_data() {
        let rdata = [
            0x00, 0xFF, // OPT code
            0x00, 0x04, // OPT data size (incorrect, should be 4)
            0xDE, 0xAD, // OPT data
        ];
        assert!(OptRecordRdata::create(&rdata, &FeatureList::default()).is_none());
    }

    #[test]
    fn create_ede_opt() {
        let opt0 = EdeOpt::new(22, "Don Quixote".to_owned());
        let expected_data = [
            0x00, 0x16, b'D', b'o', b'n', b' ', b'Q', b'u', b'i', b'x', b'o', b't', b'e',
        ];
        let expected_data1 = [
            0x00, 0x08, b'M', b'a', b'n', b'h', b'a', b't', b't', b'a', b'n',
        ];
        assert_eq!(opt0.data, expected_data);
        assert_eq!(opt0.info_code(), 22);
        assert_eq!(opt0.extra_text(), "Don Quixote");

        let opt1 = EdeOpt::create(&expected_data1, &FeatureList::default()).expect("parses");
        assert_eq!(opt1.data, expected_data1);
        assert_eq!(opt1.info_code(), 8);
        assert_eq!(opt1.extra_text(), "Manhattan");
    }

    #[test]
    fn test_ede_info_code() {
        let ede_opt0 = EdeOpt::new(0, "bullettrain".to_owned());
        let ede_opt1 = EdeOpt::new(27, "ferrari".to_owned());
        let ede_opt2 = EdeOpt::new(28, "sukrit ganesh".to_owned());
        assert_eq!(ede_opt0.get_enum_from_info_code(), EdeInfoCode::OtherError);
        assert_eq!(
            ede_opt1.get_enum_from_info_code(),
            EdeInfoCode::UnsupportedNsec3IterationsValue
        );
        assert_eq!(
            ede_opt2.get_enum_from_info_code(),
            EdeInfoCode::UnrecognizedErrorCode
        );
        assert_eq!(EdeInfoCode::from_info_code(15), EdeInfoCode::Blocked);
    }

    // Test that an Opt EDE record is parsed correctly.
    #[test]
    fn parse_ede_opt_records() {
        let rdata = [
            // First OPT (non-EDE record)
            0x00, 0x06, // OPT code (6)
            0x00, 0x04, // OPT data size (4)
            0xB0, 0xBA, 0xFE, 0x77, // OPT data (Boba Fett)
            // Second OPT (EDE record)
            0x00, 0x0F, // OPT code (15 for EDE)
            0x00, 0x05, // OPT data size (info code + extra text)
            0x00, 0x0D, // EDE info code (13 for Cached Error)
            b'M', b'T', b'A', // UTF-8 EDE extra text ("MTA")
            // Third OPT (EDE record)
            0x00, 0x0F, // OPT code (15 for EDE)
            0x00, 0x06, // OPT data size (info code + extra text)
            0x00, 0x10, // EDE info code (16 for Censored)
            b'M', b'B', b'T', b'A', // UTF-8 EDE extra text ("MBTA")
        ];
        let rdata_obj = OptRecordRdata::create(&rdata, &FeatureList::default()).expect("parses");
        assert_eq!(rdata_obj.opt_count(), 3);

        let data = [0xb0, 0xba, 0xfe, 0x77];
        assert_eq!(rdata_obj.get_opts().len(), 3);
        assert_eq!(*rdata_obj.get_opts()[0], unknown(6, &data));

        let ede_opt0 = EdeOpt::new(13, "MTA".to_owned());
        let ede_opt1 = EdeOpt::new(16, "MBTA".to_owned());
        let ede_opts = rdata_obj.get_ede_opts();
        assert_eq!(ede_opts.len(), 2);
        assert_eq!(Opt::Ede(ede_opts[0].clone()), Opt::Ede(ede_opt0.clone()));
        assert_eq!(Opt::Ede(ede_opts[1].clone()), Opt::Ede(ede_opt1.clone()));

        // Check that member variables are alright.
        assert_eq!(ede_opts[0].data(), ede_opt0.data());
        assert_eq!(ede_opts[1].data(), ede_opt1.data());
        assert_eq!(ede_opts[0].extra_text(), "MTA");
        assert_eq!(ede_opts[1].extra_text(), "MBTA");
        assert_eq!(ede_opts[0].info_code(), ede_opt0.info_code());
        assert_eq!(ede_opts[1].info_code(), ede_opt1.info_code());
    }

    #[test]
    fn serialize_ede_request() {
        // This rdata indicates support for Structured EDNS Errors.
        let rdata = [
            0x00, 0x0F, // OPT code (15)
            0x00, 0x02, // OPT data size (2)
            0x00, 0x00, // Info Code (0) [Other Error]
                  // No Extra Text
        ];

        let request_rdata = EdeOpt::create_structured_errors_request();
        assert_eq!(
            Opt::Ede(request_rdata.clone()).code(),
            EDNS_EXTENDED_DNS_ERROR
        );
        assert_eq!(
            request_rdata.get_enum_from_info_code(),
            EdeInfoCode::OtherError
        );
        assert!(request_rdata.extra_text().is_empty());

        let mut opt_rdata = OptRecordRdata::default();
        opt_rdata.add_opt(Opt::Ede(request_rdata));
        assert_eq!(opt_rdata.buf(), rdata);

        // Check that create can parse itself.
        let parsed_rdata =
            OptRecordRdata::create(opt_rdata.buf(), &FeatureList::default()).expect("parses");
        assert_eq!(parsed_rdata.opt_count(), 1);
        let parsed_ede_opts = parsed_rdata.get_ede_opts();
        assert_eq!(parsed_ede_opts.len(), 1);
        assert_eq!(
            parsed_ede_opts[0].get_enum_from_info_code(),
            EdeInfoCode::OtherError
        );
        assert_eq!(parsed_ede_opts[0].extra_text(), "");
    }

    #[test]
    fn parse_filtering_details_opt_records() {
        let json = br#"{"fdbs":[{"db":"example","id":"abc123"},{"db":"second-example","id":"456","r":"ignored"}],"j":"should be ignored","c":["mailto:ignored@example.com"]}"#;
        let rdata_obj =
            OptRecordRdata::create(&ede_json_rdata(json), &features_enabled()).expect("parses");
        let ede_opts = rdata_obj.get_ede_opts();
        assert_eq!(ede_opts.len(), 1);
        let incidents = ede_opts[0].filtering_details();
        assert_eq!(incidents.len(), 2);
        assert_eq!(incidents[0].database_operator_id, "example");
        assert_eq!(incidents[0].incident_id, "abc123");
        assert_eq!(incidents[1].database_operator_id, "second-example");
        assert_eq!(incidents[1].incident_id, "456");
    }

    #[test]
    fn missing_ro_rejected() {
        let json = br#"{"fdbs":[{"db":"only-db"}]}"#;
        let rdata_obj =
            OptRecordRdata::create(&ede_json_rdata(json), &features_enabled()).expect("parses");
        let ede_opts = rdata_obj.get_ede_opts();
        assert_eq!(ede_opts.len(), 1);
        assert!(ede_opts[0].filtering_details().is_empty());
    }

    #[test]
    fn utf8_emoji_accepted() {
        let json = "{\"fdbs\":[{\"db\":\"💡\",\"id\":\"123\"}]}";
        let rdata_obj =
            OptRecordRdata::create(&ede_json_rdata(json.as_bytes()), &features_enabled())
                .expect("parses");
        let ede_opts = rdata_obj.get_ede_opts();
        assert_eq!(ede_opts.len(), 1);
        assert!(!ede_opts[0].filtering_details().is_empty());
    }

    #[test]
    fn surrogate_pair_accepted() {
        let json = br#"{"fdbs":[{"db":"\uD83D\uDCA9","id":"pile"}]}"#;
        let rdata_obj =
            OptRecordRdata::create(&ede_json_rdata(json), &features_enabled()).expect("parses");
        let ede_opts = rdata_obj.get_ede_opts();
        assert_eq!(ede_opts.len(), 1);
        assert!(!ede_opts[0].filtering_details().is_empty());
    }

    /// The cases that are rejected: the filtering details are empty, but the
    /// EDE option is still present.
    fn assert_filtering_details_rejected(json: &[u8]) {
        let rdata_obj =
            OptRecordRdata::create(&ede_json_rdata(json), &features_enabled()).expect("parses");
        let ede_opts = rdata_obj.get_ede_opts();
        assert_eq!(ede_opts.len(), 1);
        assert!(ede_opts[0].filtering_details().is_empty());
    }

    #[test]
    fn unpaired_high_surrogate_rejected() {
        assert_filtering_details_rejected(br#"{"fdbs":[{"db":"\uD800","id":"x"}]}"#);
    }

    #[test]
    fn unpaired_low_surrogate_rejected() {
        assert_filtering_details_rejected(br#""fdbs"[{"db":"\uDEAD","id":"x"}]}"#);
    }

    #[test]
    fn swapped_surrogate_rejected() {
        assert_filtering_details_rejected(br#"{"fdbs":[{"db":"\uDEAD\uD800","id":"x"}]}"#);
    }

    #[test]
    fn non_string_inc_rejected() {
        assert_filtering_details_rejected(br#"{"fdbs":[{"db":"db","id":false}]}"#);
    }

    #[test]
    fn key_order_variant_accepted() {
        let json = br#"{"fdbs":[{"id":"incident","db":"database"}]}"#;
        let rdata_obj =
            OptRecordRdata::create(&ede_json_rdata(json), &features_enabled()).expect("parses");
        let ede_opts = rdata_obj.get_ede_opts();
        assert_eq!(ede_opts.len(), 1);
        assert!(!ede_opts[0].filtering_details().is_empty());
    }

    #[test]
    fn unicode_non_character_fdd0_rejected() {
        assert_filtering_details_rejected(br#"{"fdbs":[{"db":"\uFDD0","id":"ok"}]}"#);
    }

    #[test]
    fn unicode_non_character_fffe_rejected() {
        assert_filtering_details_rejected(br#"{"fdbs":[{"db":"\uFFFE","id":"ok"}]}"#);
    }

    // Filtering details are not parsed when the feature is disabled, even if the
    // JSON fields "fdbs[].db" and "fdbs[].id" are present.
    #[test]
    fn feature_disabled() {
        let json = br#"{"fdbs":[{"db":"exampleResolver","id":"abc123"}]}"#;
        let rdata_obj =
            OptRecordRdata::create(&ede_json_rdata(json), &FeatureList::default()).expect("parses");
        let ede_opts = rdata_obj.get_ede_opts();
        assert_eq!(ede_opts.len(), 1);
        assert!(ede_opts[0].filtering_details().is_empty());
    }

    #[test]
    fn opt_equality() {
        // `rdata_obj0` second opt has extra text "BIOS".
        // `rdata_obj1` second opt has extra text "BIOO".
        // rdata_obj0 and rdata_obj1 have 2 common Opts and 1 different one.
        let mut rdata_obj0 = OptRecordRdata::default();
        rdata_obj0.add_opt(unknown(6, &[0xb0, 0xba, 0xfe, 0x77]));
        rdata_obj0.add_opt(Opt::Ede(EdeOpt::new(13, "USA".to_owned())));
        rdata_obj0.add_opt(Opt::Ede(EdeOpt::new(16, "BIOS".to_owned())));
        assert_eq!(rdata_obj0.opt_count(), 3);

        let mut rdata_obj1 = OptRecordRdata::default();
        rdata_obj1.add_opt(unknown(6, &[0xb0, 0xba, 0xfe, 0x77]));
        rdata_obj1.add_opt(Opt::Ede(EdeOpt::new(13, "USA".to_owned())));
        rdata_obj1.add_opt(Opt::Ede(EdeOpt::new(16, "BIOO".to_owned())));
        assert_eq!(rdata_obj1.opt_count(), 3);

        let opts0 = rdata_obj0.get_opts();
        let opts1 = rdata_obj1.get_opts();
        let ede_opts0 = rdata_obj0.get_ede_opts();
        let ede_opts1 = rdata_obj1.get_ede_opts();
        assert_eq!(opts0.len(), 3);
        assert_eq!(opts1.len(), 3);
        assert_eq!(ede_opts0.len(), 2);
        assert_eq!(ede_opts1.len(), 2);

        // Opt equality.
        assert_eq!(opts0[0], opts1[0]);
        assert_eq!(opts0[1], opts1[1]);
        assert_ne!(opts0[0], opts1[1]);

        // EdeOpt equality.
        assert_eq!(
            Opt::Ede(ede_opts0[0].clone()),
            Opt::Ede(ede_opts1[0].clone())
        );
        assert_ne!(
            Opt::Ede(ede_opts0[1].clone()),
            Opt::Ede(ede_opts1[1].clone())
        );

        // EdeOpt equality with Opt.
        assert_eq!(Opt::Ede(ede_opts0[0].clone()), opts1[1].clone());
        assert_ne!(Opt::Ede(ede_opts0[1].clone()), opts1[2].clone());

        // Opt equality with EdeOpt. Should work if the raw data matches.
        assert_eq!(opts1[1].clone(), Opt::Ede(ede_opts0[0].clone()));
        assert_ne!(opts1[2].clone(), Opt::Ede(ede_opts0[1].clone()));
    }

    // The rdata is rejected if the data section of an EDE record is too small
    // (under 2 bytes).
    #[test]
    fn ede_record_too_small() {
        let rdata = [
            0x00, 0x0F, // OPT code (15 for EDE)
            0x00, 0x01, // OPT data size (info code + extra text)
            0x00, // Fragment of Info Code
        ];
        assert!(OptRecordRdata::create(&rdata, &FeatureList::default()).is_none());
    }

    #[test]
    fn ede_record_no_extra_text() {
        let rdata = [
            0x00, 0x0F, // OPT code (15 for EDE)
            0x00, 0x02, // OPT data size (info code + extra text)
            0x00, 0x05, // Info Code
        ];
        let expected_data = [0x00, 0x05];
        let rdata_obj = OptRecordRdata::create(&rdata, &FeatureList::default()).expect("parses");
        let ede_opts = rdata_obj.get_ede_opts();
        assert_eq!(ede_opts.len(), 1);
        assert_eq!(ede_opts[0].data(), expected_data);
        assert_eq!(ede_opts[0].info_code(), 5);
        assert_eq!(ede_opts[0].extra_text(), "");
    }

    // An EDE record with non-UTF-8 extra text fails to parse.
    #[test]
    fn ede_record_extra_text_non_utf8() {
        let rdata = [
            0x00, 0x0F, // OPT code (15 for EDE)
            0x00, 0x06, // OPT data size (info code + extra text)
            0x00, 0x05, // Info Code
            0xB1, 0x05, 0xF0, 0x0D, // Extra Text (non-UTF-8)
        ];
        assert!(OptRecordRdata::create(&rdata, &FeatureList::default()).is_none());
    }

    #[test]
    fn ede_record_unknown_info_code() {
        let rdata = [
            0x00, 0x0F, // OPT code (15 for EDE)
            0x00, 0x08, // OPT data size (info code + extra text)
            0x00, 0x44, // Info Code (68 doesn't exist)
            b'B', b'O', b'S', b'T', b'O', b'N', // Extra Text ("BOSTON")
        ];
        let expected_data = [0x00, 0x44, b'B', b'O', b'S', b'T', b'O', b'N'];
        let rdata_obj = OptRecordRdata::create(&rdata, &FeatureList::default()).expect("parses");
        let ede_opts = rdata_obj.get_ede_opts();
        assert_eq!(ede_opts.len(), 1);
        assert_eq!(ede_opts[0].data(), expected_data);
        assert_eq!(ede_opts[0].info_code(), 68);
        assert_eq!(ede_opts[0].extra_text(), "BOSTON");
        assert_eq!(
            ede_opts[0].get_enum_from_info_code(),
            EdeInfoCode::UnrecognizedErrorCode
        );
    }

    #[test]
    fn create_padding_opt() {
        let opt0 = PaddingOpt::with_len(12);
        let expected_data = [0u8; 12];
        let expected_data1 = b"MASSACHUSETTS";
        assert_eq!(opt0.data, expected_data);
        assert_eq!(opt0.data.len(), 12);

        let opt1 = PaddingOpt::new(expected_data1);
        assert_eq!(opt1.data, expected_data1);
        assert_eq!(opt1.data.len(), 13);
    }

    #[test]
    fn parse_padding_opt() {
        let padding = [0xb0, 0x03, 0x0f, 0xb0, 0xba, 0xfe, 0x77];
        let mut rdata = vec![0x00, 0x0C, 0x00, padding.len() as u8];
        rdata.extend_from_slice(&padding);
        let rdata_obj = OptRecordRdata::create(&rdata, &FeatureList::default()).expect("parses");
        assert_eq!(rdata_obj.opt_count(), 1);
        assert_eq!(rdata_obj.get_opts().len(), 1);
        assert_eq!(rdata_obj.get_padding_opts().len(), 1);

        // Check elements.
        let opt0 = Opt::Padding(PaddingOpt::new(&padding));
        assert_eq!(*rdata_obj.get_opts()[0], opt0);
        assert_eq!(Opt::Padding(rdata_obj.get_padding_opts()[0].clone()), opt0);
        assert_eq!(opt0.data().len(), 7);
    }

    #[test]
    fn add_opt_to_opt_record() {
        // This is just the rdata portion of an OPT record, rather than a complete
        // record.
        let expected_rdata = [
            0x00, 0xFF, // OPT code
            0x00, 0x04, // OPT data size
            0xDE, 0xAD, 0xBE, 0xEF, // OPT data
        ];
        let mut rdata = OptRecordRdata::default();
        rdata.add_opt(unknown(255, &[0xde, 0xad, 0xbe, 0xef]));
        assert_eq!(rdata.buf(), expected_rdata);
    }

    // Equality must be order sensitive. If Opts are the same but inserted in a
    // different order, the rdata is not equal.
    #[test]
    fn equality_is_opt_order_sensitive() {
        let data0 = [0xb0, 0xba, 0xfe, 0x77];
        let data1 = [0xb1, 0x05, 0xf0, 0x0d];

        // Control rdata.
        let mut rdata_obj0 = OptRecordRdata::default();
        rdata_obj0.add_opt(unknown(1, &data0));
        rdata_obj0.add_opt(unknown(2, &data1));
        assert_eq!(rdata_obj0.opt_count(), 2);

        // Same as `rdata_obj0`.
        let mut rdata_obj1 = OptRecordRdata::default();
        rdata_obj1.add_opt(unknown(1, &data0));
        rdata_obj1.add_opt(unknown(2, &data1));
        assert_eq!(rdata_obj1.opt_count(), 2);
        assert_eq!(rdata_obj0, rdata_obj1);

        // Same contents as `rdata_obj0` and `rdata_obj1`, but a different order.
        let mut rdata_obj2 = OptRecordRdata::default();
        rdata_obj2.add_opt(unknown(2, &data1));
        rdata_obj2.add_opt(unknown(1, &data0));
        assert_eq!(rdata_obj2.opt_count(), 2);

        // Order matters: obj0 and obj2 contain the same Opts in different order.
        assert!(!rdata_obj0.is_equal(&rdata_obj2));
        assert_ne!(rdata_obj0, rdata_obj2);

        // Contains only the first opt of `rdata_obj0`. The second is added later.
        let mut rdata_obj3 = OptRecordRdata::default();
        rdata_obj3.add_opt(unknown(1, &data0));
        assert_eq!(rdata_obj3.opt_count(), 1);
        assert!(!rdata_obj0.is_equal(&rdata_obj3));
        rdata_obj3.add_opt(unknown(2, &data1));
        assert!(rdata_obj0.is_equal(&rdata_obj3));

        assert_eq!(rdata_obj0, rdata_obj1);
        assert_ne!(rdata_obj0, rdata_obj2);
    }

    // GetOpts() sorts by key, then by insertion order.
    #[test]
    fn test_get_opts_order() {
        let mut rdata_obj0 = OptRecordRdata::default();
        let data0 = [0x33, 0x33];
        let data1 = [0x11, 0x11];
        let data2 = [0x22, 0x22];
        rdata_obj0.add_opt(unknown(10, &data0));
        rdata_obj0.add_opt(unknown(5, &data1));
        rdata_obj0.add_opt(unknown(5, &data2));
        assert_eq!(rdata_obj0.opt_count(), 3);

        let opts = rdata_obj0.get_opts();
        assert_eq!(opts[0].data(), [0x11, 0x11]); // opt code 5 (inserted first)
        assert_eq!(opts[1].data(), [0x22, 0x22]); // opt code 5 (inserted second)
        assert_eq!(opts[2].data(), [0x33, 0x33]); // opt code 10
    }
}
