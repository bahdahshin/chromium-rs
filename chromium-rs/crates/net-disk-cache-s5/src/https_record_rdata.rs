// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/https_record_rdata.h` and `.cc`.
//!
//! The C++ class `HttpsRecordRdata` has two subclasses, the alias form and the
//! service form. Here it is an enum, [`HttpsRecordRdata`], with the two
//! variants.
//!
//! Names and ALPN IDs are bytes, as in the C++ `std::string`. They are not
//! checked for UTF-8.

use std::any::Any;
use std::collections::BTreeSet;

use chromium_base::bytes::Reader;
use net_base_s1::ip_address::IPAddress;
use net_cert_s2::dns_protocol::{
    HTTPS_SERVICE_PARAM_KEY_ALPN, HTTPS_SERVICE_PARAM_KEY_ECH_CONFIG,
    HTTPS_SERVICE_PARAM_KEY_IPV4_HINT, HTTPS_SERVICE_PARAM_KEY_IPV6_HINT,
    HTTPS_SERVICE_PARAM_KEY_MANDATORY, HTTPS_SERVICE_PARAM_KEY_NO_DEFAULT_ALPN,
    HTTPS_SERVICE_PARAM_KEY_PORT, TYPE_HTTPS,
};
use net_dns_14::record_rdata::RecordRdata;
use net_http_s2::dns_names_util::{
    network_to_dotted_name_from_reader, read_u16_length_prefixed, read_u8_length_prefixed,
};

/// `HttpsRecordPriority`.
pub type HttpsRecordPriority = u16;

/// The service parameters that are supported: `kSupportedKeys`. Sorted.
const SUPPORTED_KEYS: [u16; 7] = [
    HTTPS_SERVICE_PARAM_KEY_MANDATORY,
    HTTPS_SERVICE_PARAM_KEY_ALPN,
    HTTPS_SERVICE_PARAM_KEY_NO_DEFAULT_ALPN,
    HTTPS_SERVICE_PARAM_KEY_PORT,
    HTTPS_SERVICE_PARAM_KEY_IPV4_HINT,
    HTTPS_SERVICE_PARAM_KEY_ECH_CONFIG,
    HTTPS_SERVICE_PARAM_KEY_IPV6_HINT,
];

/// `IsSupportedKey`. The C++ uses it only in `DCHECK`s.
fn is_supported_key(key: u16) -> bool {
    SUPPORTED_KEYS.contains(&key)
}

/// `HasValidSize` for HTTPS data: at least the priority and an empty name.
fn has_valid_size(data: &[u8]) -> bool {
    const HTTPS_RDATA_MINIMUM_SIZE: usize = 3;
    data.len() >= HTTPS_RDATA_MINIMUM_SIZE
}

/// `ReadNextServiceParam`: reads a key, which must be larger than `last_key`,
/// and its length-prefixed value.
fn read_next_service_param<'a>(
    last_key: Option<u16>,
    reader: &mut Reader<'a>,
) -> Option<(u16, &'a [u8])> {
    let key = reader.u16_be()?;
    if last_key.is_some_and(|last| last >= key) {
        return None;
    }
    let mut value: &[u8] = &[];
    if !read_u16_length_prefixed(reader, &mut value) {
        return None;
    }
    Some((key, value))
}

/// Moves to the next parameter, if any is left. `key` and `value` keep their
/// values when the reader is at the end.
fn advance_service_param<'a>(
    reader: &mut Reader<'a>,
    key: &mut u16,
    value: &mut &'a [u8],
) -> Option<()> {
    if !reader.remaining().is_empty() {
        let (next_key, next_value) = read_next_service_param(Some(*key), reader)?;
        *key = next_key;
        *value = next_value;
    }
    Some(())
}

/// `ParseMandatoryKeys`. The keys are in ascending order, and at least one is
/// present. The key `mandatory` cannot be listed.
fn parse_mandatory_keys(param_value: &[u8]) -> Option<BTreeSet<u16>> {
    let mut reader = Reader::new(param_value);
    let mut mandatory_keys: Vec<u16> = Vec::new();
    // A do-while loop, so that at least one key is required.
    loop {
        let key = reader.u16_be()?;
        if key == HTTPS_SERVICE_PARAM_KEY_MANDATORY {
            return None;
        }
        if mandatory_keys.last().is_some_and(|&last| key <= last) {
            return None;
        }
        mandatory_keys.push(key);
        if reader.remaining().is_empty() {
            break;
        }
    }
    Some(mandatory_keys.into_iter().collect())
}

/// `ParseAlpnIds`. Each ID is at least one byte long.
fn parse_alpn_ids(param_value: &[u8]) -> Option<Vec<Vec<u8>>> {
    let mut reader = Reader::new(param_value);
    let mut alpn_ids = Vec::new();
    loop {
        let mut alpn_id: &[u8] = &[];
        if !read_u8_length_prefixed(&mut reader, &mut alpn_id) {
            return None;
        }
        if alpn_id.is_empty() {
            return None;
        }
        alpn_ids.push(alpn_id.to_vec());
        if reader.remaining().is_empty() {
            break;
        }
    }
    Some(alpn_ids)
}

/// `ParseIpAddresses<ADDRESS_SIZE>`: a list of addresses of `N` bytes each.
fn parse_ip_addresses<const N: usize>(param_value: &[u8]) -> Option<Vec<IPAddress>> {
    let mut reader = Reader::new(param_value);
    let mut addresses = Vec::new();
    loop {
        let bytes: [u8; N] = reader.array()?;
        let address = IPAddress::new(&bytes);
        debug_assert!(address.is_valid());
        addresses.push(address);
        if reader.remaining().is_empty() {
            break;
        }
    }
    Some(addresses)
}

/// `HttpsRecordRdata`: the RDATA of an HTTPS record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HttpsRecordRdata {
    Alias(AliasFormHttpsRecordRdata),
    Service(ServiceFormHttpsRecordRdata),
}

impl HttpsRecordRdata {
    /// The record type, `kType`.
    pub const TYPE: u16 = TYPE_HTTPS;

    /// `HttpsRecordRdata::Parse`: `None` if the data is malformed. The alias
    /// form has priority 0, and the service form any other.
    pub fn parse(data: &[u8]) -> Option<HttpsRecordRdata> {
        if !has_valid_size(data) {
            return None;
        }
        let mut reader = Reader::new(data);
        let priority = reader.u16_be()?;
        if priority == 0 {
            return AliasFormHttpsRecordRdata::parse(data).map(HttpsRecordRdata::Alias);
        }
        ServiceFormHttpsRecordRdata::parse(data).map(HttpsRecordRdata::Service)
    }

    /// `IsEqual(const HttpsRecordRdata*)`: the same form, with the same data.
    pub fn is_equal_https(&self, other: &HttpsRecordRdata) -> bool {
        match (self, other) {
            (HttpsRecordRdata::Alias(a), HttpsRecordRdata::Alias(b)) => a.is_equal(b),
            (HttpsRecordRdata::Service(a), HttpsRecordRdata::Service(b)) => a.is_equal(b),
            _ => false,
        }
    }

    /// `IsAlias`.
    pub fn is_alias(&self) -> bool {
        matches!(self, HttpsRecordRdata::Alias(_))
    }

    /// `AsAliasForm`.
    ///
    /// # Panics
    ///
    /// Panics if this is not the alias form, as the C++ `CHECK` does.
    pub fn as_alias_form(&self) -> &AliasFormHttpsRecordRdata {
        match self {
            HttpsRecordRdata::Alias(alias) => alias,
            HttpsRecordRdata::Service(_) => panic!("CHECK(IsAlias()) failed"),
        }
    }

    /// `AsServiceForm`.
    ///
    /// # Panics
    ///
    /// Panics if this is not the service form, as the C++ `CHECK` does.
    pub fn as_service_form(&self) -> &ServiceFormHttpsRecordRdata {
        match self {
            HttpsRecordRdata::Service(service) => service,
            HttpsRecordRdata::Alias(_) => panic!("CHECK(!IsAlias()) failed"),
        }
    }
}

impl RecordRdata for HttpsRecordRdata {
    /// `IsEqual(const RecordRdata*)`: false unless `other` is an HTTPS record.
    fn is_equal(&self, other: &dyn RecordRdata) -> bool {
        if other.rtype() != Self::TYPE {
            return false;
        }
        other
            .as_any()
            .downcast_ref::<HttpsRecordRdata>()
            .is_some_and(|https| self.is_equal_https(https))
    }

    /// `Type`.
    fn rtype(&self) -> u16 {
        Self::TYPE
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `AliasFormHttpsRecordRdata`: priority 0, and the name of the alias target.
/// Parameters are read, and ignored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AliasFormHttpsRecordRdata {
    alias_name: Vec<u8>,
}

impl AliasFormHttpsRecordRdata {
    /// `AliasFormHttpsRecordRdata(std::string alias_name)`.
    pub fn new(alias_name: Vec<u8>) -> Self {
        Self { alias_name }
    }

    /// `AliasFormHttpsRecordRdata::Parse`. `None` if the data is malformed.
    pub fn parse(data: &[u8]) -> Option<AliasFormHttpsRecordRdata> {
        let mut reader = Reader::new(data);
        let priority = reader.u16_be()?;
        if priority != 0 {
            return None;
        }
        let alias_name = network_to_dotted_name_from_reader(&mut reader, true)?;

        // The parameters are read to check them, and then ignored.
        let mut last_param_key: Option<u16> = None;
        while !reader.remaining().is_empty() {
            let (param_key, _param_value) = read_next_service_param(last_param_key, &mut reader)?;
            last_param_key = Some(param_key);
        }
        Some(AliasFormHttpsRecordRdata::new(alias_name))
    }

    /// `IsEqual(const HttpsRecordRdata*)` between two alias forms.
    pub fn is_equal(&self, other: &AliasFormHttpsRecordRdata) -> bool {
        self.alias_name == other.alias_name
    }

    /// `alias_name()`.
    pub fn alias_name(&self) -> &[u8] {
        &self.alias_name
    }
}

/// `ServiceFormHttpsRecordRdata`: a priority above 0, the name of the service,
/// and the supported parameters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceFormHttpsRecordRdata {
    priority: HttpsRecordPriority,
    service_name: Vec<u8>,
    /// Sorted, without repeats (`base::flat_set`).
    mandatory_keys: BTreeSet<u16>,
    alpn_ids: Vec<Vec<u8>>,
    default_alpn: bool,
    port: Option<u16>,
    ipv4_hint: Vec<IPAddress>,
    ech_config: Vec<u8>,
    ipv6_hint: Vec<IPAddress>,
}

impl ServiceFormHttpsRecordRdata {
    /// `ServiceFormHttpsRecordRdata(...)`.
    ///
    /// # Panics
    ///
    /// Panics (in debug builds) if `priority` is 0, or if the mandatory keys
    /// list the mandatory key itself, as the C++ `DCHECK`s do.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        priority: HttpsRecordPriority,
        service_name: Vec<u8>,
        mandatory_keys: BTreeSet<u16>,
        alpn_ids: Vec<Vec<u8>>,
        default_alpn: bool,
        port: Option<u16>,
        ipv4_hint: Vec<IPAddress>,
        ech_config: Vec<u8>,
        ipv6_hint: Vec<IPAddress>,
    ) -> Self {
        debug_assert_ne!(priority, 0);
        debug_assert!(!mandatory_keys.contains(&HTTPS_SERVICE_PARAM_KEY_MANDATORY));
        debug_assert!(ipv4_hint.iter().all(IPAddress::is_ipv4));
        debug_assert!(ipv6_hint.iter().all(IPAddress::is_ipv6));
        Self {
            priority,
            service_name,
            mandatory_keys,
            alpn_ids,
            default_alpn,
            port,
            ipv4_hint,
            ech_config,
            ipv6_hint,
        }
    }

    /// `ServiceFormHttpsRecordRdata::Parse`. `None` if the data is malformed.
    pub fn parse(data: &[u8]) -> Option<ServiceFormHttpsRecordRdata> {
        let mut reader = Reader::new(data);
        let priority = reader.u16_be()?;
        if priority == 0 {
            return None;
        }
        let service_name = network_to_dotted_name_from_reader(&mut reader, true)?;

        if reader.remaining().is_empty() {
            return Some(ServiceFormHttpsRecordRdata::new(
                priority,
                service_name,
                BTreeSet::new(),
                Vec::new(),
                true,
                None,
                Vec::new(),
                Vec::new(),
                Vec::new(),
            ));
        }

        let (mut param_key, mut param_value) = read_next_service_param(None, &mut reader)?;
        // Keys below the mandatory key (0) are not possible, as it is the
        // smallest key.

        let mut mandatory_keys = BTreeSet::new();
        if param_key == HTTPS_SERVICE_PARAM_KEY_MANDATORY {
            debug_assert!(is_supported_key(param_key));
            mandatory_keys = parse_mandatory_keys(param_value)?;
            advance_service_param(&mut reader, &mut param_key, &mut param_value)?;
        }

        let mut alpn_ids = Vec::new();
        if param_key == HTTPS_SERVICE_PARAM_KEY_ALPN {
            debug_assert!(is_supported_key(param_key));
            alpn_ids = parse_alpn_ids(param_value)?;
            advance_service_param(&mut reader, &mut param_key, &mut param_value)?;
        }

        let mut default_alpn = true;
        if param_key == HTTPS_SERVICE_PARAM_KEY_NO_DEFAULT_ALPN {
            debug_assert!(is_supported_key(param_key));
            if !param_value.is_empty() {
                return None;
            }
            default_alpn = false;
            advance_service_param(&mut reader, &mut param_key, &mut param_value)?;
        }

        let mut port = None;
        if param_key == HTTPS_SERVICE_PARAM_KEY_PORT {
            debug_assert!(is_supported_key(param_key));
            let port_val = match param_value {
                [hi, lo] => u16::from_be_bytes([*hi, *lo]),
                _ => return None,
            };
            port = Some(port_val);
            advance_service_param(&mut reader, &mut param_key, &mut param_value)?;
        }

        let mut ipv4_hint = Vec::new();
        if param_key == HTTPS_SERVICE_PARAM_KEY_IPV4_HINT {
            debug_assert!(is_supported_key(param_key));
            ipv4_hint = parse_ip_addresses::<{ IPAddress::IPV4_ADDRESS_SIZE }>(param_value)?;
            advance_service_param(&mut reader, &mut param_key, &mut param_value)?;
        }

        let mut ech_config = Vec::new();
        if param_key == HTTPS_SERVICE_PARAM_KEY_ECH_CONFIG {
            debug_assert!(is_supported_key(param_key));
            ech_config = param_value.to_vec();
            advance_service_param(&mut reader, &mut param_key, &mut param_value)?;
        }

        let mut ipv6_hint = Vec::new();
        if param_key == HTTPS_SERVICE_PARAM_KEY_IPV6_HINT {
            debug_assert!(is_supported_key(param_key));
            ipv6_hint = parse_ip_addresses::<{ IPAddress::IPV6_ADDRESS_SIZE }>(param_value)?;
            advance_service_param(&mut reader, &mut param_key, &mut param_value)?;
        }

        // The keys after the supported ones are read to check the order, and
        // then ignored. `param_key` is the last key read.
        if param_key > HTTPS_SERVICE_PARAM_KEY_IPV6_HINT {
            loop {
                debug_assert!(!is_supported_key(param_key));
                if reader.remaining().is_empty() {
                    break;
                }
                let (next_key, _) = read_next_service_param(Some(param_key), &mut reader)?;
                param_key = next_key;
            }
        }

        Some(ServiceFormHttpsRecordRdata::new(
            priority,
            service_name,
            mandatory_keys,
            alpn_ids,
            default_alpn,
            port,
            ipv4_hint,
            ech_config,
            ipv6_hint,
        ))
    }

    /// `IsEqual(const HttpsRecordRdata*)` between two service forms.
    pub fn is_equal(&self, other: &ServiceFormHttpsRecordRdata) -> bool {
        self == other
    }

    /// `IsCompatible`: true if every mandatory key is supported by this parser.
    pub fn is_compatible(&self) -> bool {
        self.mandatory_keys.iter().all(|&mandatory_key| {
            debug_assert_ne!(mandatory_key, HTTPS_SERVICE_PARAM_KEY_MANDATORY);
            SUPPORTED_KEYS.contains(&mandatory_key)
        })
    }

    /// `priority()`.
    pub fn priority(&self) -> HttpsRecordPriority {
        self.priority
    }

    /// `service_name()`.
    pub fn service_name(&self) -> &[u8] {
        &self.service_name
    }

    /// `mandatory_keys()`.
    pub fn mandatory_keys(&self) -> &BTreeSet<u16> {
        &self.mandatory_keys
    }

    /// `alpn_ids()`.
    pub fn alpn_ids(&self) -> &[Vec<u8>] {
        &self.alpn_ids
    }

    /// `default_alpn()`.
    pub fn default_alpn(&self) -> bool {
        self.default_alpn
    }

    /// `port()`.
    pub fn port(&self) -> Option<u16> {
        self.port
    }

    /// `ipv4_hint()`.
    pub fn ipv4_hint(&self) -> &[IPAddress] {
        &self.ipv4_hint
    }

    /// `ech_config()`.
    pub fn ech_config(&self) -> &[u8] {
        &self.ech_config
    }

    /// `ipv6_hint()`.
    pub fn ipv6_hint(&self) -> &[IPAddress] {
        &self.ipv6_hint
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_alias() {
        let rdata_bytes: &[u8] = b"\x00\x00\x08chromium\x03org\x00";
        let rdata = HttpsRecordRdata::parse(rdata_bytes).expect("alias parses");

        let expected = AliasFormHttpsRecordRdata::new(b"chromium.org".to_vec());
        assert!(rdata.is_equal_https(&HttpsRecordRdata::Alias(expected)));

        assert!(rdata.is_alias());
        assert_eq!(rdata.as_alias_form().alias_name(), b"chromium.org");
    }

    #[test]
    fn parse_alias_with_empty_name() {
        let rdata_bytes: &[u8] = b"\x00\x00\x00";
        let rdata = HttpsRecordRdata::parse(rdata_bytes).expect("alias parses");

        let expected = AliasFormHttpsRecordRdata::new(Vec::new());
        assert!(rdata.is_equal_https(&HttpsRecordRdata::Alias(expected)));

        assert!(rdata.is_alias());
        assert!(rdata.as_alias_form().alias_name().is_empty());
    }

    #[test]
    fn ignore_alias_params() {
        // Alias name chromium.org, then the parameter no-default-alpn.
        let rdata_bytes: &[u8] = b"\x00\x00\x08chromium\x03org\x00\x00\x02\x00\x00";
        let rdata = HttpsRecordRdata::parse(rdata_bytes).expect("alias parses");

        let expected = AliasFormHttpsRecordRdata::new(b"chromium.org".to_vec());
        assert!(rdata.is_equal_https(&HttpsRecordRdata::Alias(expected)));

        assert!(rdata.is_alias());
        assert_eq!(rdata.as_alias_form().alias_name(), b"chromium.org");
    }

    #[test]
    fn parses_service() {
        let rdata_bytes: &[u8] = b"\x00\x01\x08chromium\x03org\x00\
            \x00\x00\x00\x0c\x00\x01\x00\x02\x00\x03\x00\x04\x00\x05\x00\x06\
            \x00\x01\x00\x08\x03foo\x03bar\
            \x00\x02\x00\x00\
            \x00\x03\x00\x02\x00\x2e\
            \x00\x04\x00\x04\x08\x08\x08\x08\
            \x00\x05\x00\x05hello\
            \x00\x06\x00\x10\x20\x01\x48\x60\x48\x60\x00\x00\x00\x00\x00\x00\x00\x00\x88\x88\
            \x00\x07\x00\x03foo";
        let ech_config_testdata = b"hello".to_vec();
        let rdata = HttpsRecordRdata::parse(rdata_bytes).expect("service parses");

        let expected_ipv6 = IPAddress::from_ip_literal("2001:4860:4860::8888").expect("literal");
        let mandatory: BTreeSet<u16> = [1, 2, 3, 4, 5, 6].into_iter().collect();
        let expected = ServiceFormHttpsRecordRdata::new(
            1,
            b"chromium.org".to_vec(),
            mandatory,
            vec![b"foo".to_vec(), b"bar".to_vec()],
            false,
            Some(46),
            vec![IPAddress::from_ipv4(8, 8, 8, 8)],
            ech_config_testdata,
            vec![expected_ipv6],
        );
        assert!(rdata.is_equal_https(&HttpsRecordRdata::Service(expected)));

        assert!(!rdata.is_alias());
        let service = rdata.as_service_form();
        assert_eq!(service.priority(), 1);
        assert_eq!(service.service_name(), b"chromium.org");
        assert_eq!(
            service
                .mandatory_keys()
                .iter()
                .copied()
                .collect::<Vec<u16>>(),
            vec![1, 2, 3, 4, 5, 6]
        );
        assert_eq!(service.alpn_ids(), &[b"foo".to_vec(), b"bar".to_vec()]);
        assert!(!service.default_alpn());
        assert_eq!(service.port(), Some(46));
        assert_eq!(service.ipv4_hint(), &[IPAddress::from_ipv4(8, 8, 8, 8)]);
        assert_eq!(service.ech_config(), b"hello");
        assert_eq!(service.ipv6_hint(), &[expected_ipv6]);
        assert!(service.is_compatible());
    }

    #[test]
    fn service_with_malformed_data_at_end() {
        // Unknown keys 7 and 13940 are read, then 13940 repeats: rejected.
        let rdata_bytes: &[u8] = b"\x00\x01\x08chromium\x03org\x00\
            \x00\x00\x00\x0c\x00\x01\x00\x02\x00\x03\x00\x04\x00\x05\x00\x06\
            \x00\x01\x00\x08\x03foo\x03bar\
            \x00\x07\x00\x03foo\
            \x36\x74\x00\x03bar\
            \x36\x74\x00\x03bar";
        assert_eq!(None, HttpsRecordRdata::parse(rdata_bytes));
    }

    #[test]
    fn reject_corrupt_rdata() {
        // The ALPN length is 5, but only 2 bytes follow.
        let rdata_bytes: &[u8] = b"\x00\x05\x08chromium\x03org\x00\x00\x01\x00\x05hi";
        assert_eq!(None, HttpsRecordRdata::parse(rdata_bytes));
    }

    #[test]
    fn alias_is_equal_rejects_wrong_type() {
        let alias =
            HttpsRecordRdata::Alias(AliasFormHttpsRecordRdata::new(b"alias.name.test".to_vec()));
        let service = HttpsRecordRdata::Service(ServiceFormHttpsRecordRdata::new(
            1,
            b"service.name.test".to_vec(),
            BTreeSet::new(),
            Vec::new(),
            true,
            None,
            Vec::new(),
            Vec::new(),
            Vec::new(),
        ));
        assert!(alias.is_equal_https(&alias));
        assert!(!alias.is_equal_https(&service));
    }

    #[test]
    fn service_is_equal_rejects_wrong_type() {
        let alias =
            HttpsRecordRdata::Alias(AliasFormHttpsRecordRdata::new(b"alias.name.test".to_vec()));
        let service = HttpsRecordRdata::Service(ServiceFormHttpsRecordRdata::new(
            1,
            b"service.name.test".to_vec(),
            BTreeSet::new(),
            Vec::new(),
            true,
            None,
            Vec::new(),
            Vec::new(),
            Vec::new(),
        ));
        assert!(!service.is_equal_https(&alias));
        assert!(service.is_equal_https(&service));
    }
}
