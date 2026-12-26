// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `net/dns/host_resolver_internal_result.h` and
//! `net/dns/host_resolver_internal_result.cc`: the parsed results of the
//! host resolver, with their serialization to `base::Value`.
//!
//! The C++ class hierarchy is a `HostResolverInternalResult` base with four
//! subclasses. Here the common fields are in [`Base`], each subclass is a
//! struct that holds a `Base`, and [`HostResolverInternalResult`] is the enum
//! of the four. The [`ResultFields`] trait gives the accessors of the base to
//! each of them.

use std::collections::{BTreeSet, HashMap};
use std::fmt;

use chromium_base::time::{Time, TimeTicks};
use chromium_base::value::{Dict, Value};
use components_prefs_s2::value_conv::{time_to_value, value_to_time};
use net_base_s1::ip_address::IPAddress;
use net_base_s2::host_port_pair::HostPortPair;
use net_base_s2::ip_endpoint::{IPEndPoint, InterfaceNames};
use net_base_s5::connection_endpoint_metadata::ConnectionEndpointMetadata;
use net_disk_cache_s5::https_record_rdata::HttpsRecordPriority;
use net_dns_s1::dns_query_type::{DnsQueryType, DNS_QUERY_TYPES};
use third_party_api::icu::Idna;
use url_4::component::Component;
use url_s1::url_canon::{CanonHostInfo, Family};
use url_s2::url_canon_stdstring::StdStringCanonOutput;
use url_s3::url_canon_host::canonicalize_host_verbose;

/// The `base::Value` keys.
const VALUE_DOMAIN_NAME_KEY: &str = "domain_name";
const VALUE_QUERY_TYPE_KEY: &str = "query_type";
const VALUE_TYPE_KEY: &str = "type";
const VALUE_SOURCE_KEY: &str = "source";
const VALUE_TIMED_EXPIRATION_KEY: &str = "timed_expiration";
const VALUE_ENDPOINTS_KEY: &str = "endpoints";
const VALUE_STRINGS_KEY: &str = "strings";
const VALUE_HOSTS_KEY: &str = "hosts";
const VALUE_METADATAS_KEY: &str = "metadatas";
const VALUE_METADATA_WEIGHT_KEY: &str = "metadata_weight";
const VALUE_METADATA_VALUE_KEY: &str = "metadata_value";
const VALUE_ADDRESS_HINTS_KEY: &str = "address_hints";
const VALUE_IPV4_HINTS_KEY: &str = "ipv4_hints";
const VALUE_IPV6_HINTS_KEY: &str = "ipv6_hints";
const VALUE_ERROR_KEY: &str = "error";
const VALUE_ALIAS_TARGET_KEY: &str = "alias_target";

/// `HostResolverInternalResult::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultType {
    Data,
    Metadata,
    Error,
    Alias,
}

/// `HostResolverInternalResult::Source`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Dns,
    Hosts,
    Unknown,
}

/// `HostResolverInternalResult::AddressHints`: address hints from an HTTPS
/// record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AddressHints {
    pub ipv4_hints: BTreeSet<IPAddress>,
    pub ipv6_hints: BTreeSet<IPAddress>,
}

/// `HostResolverInternalMetadataResult::AddressHintsMap`, keyed by the
/// canonicalized target name.
pub type AddressHintsMap = HashMap<String, AddressHints>;

/// The fields that every result has: `HostResolverInternalResult`'s members.
#[derive(Clone, PartialEq)]
pub struct Base {
    domain_name: String,
    query_type: DnsQueryType,
    result_type: ResultType,
    source: Source,
    // Expiration logic should be based on `expiration`, for correctness
    // through system time changes. If the result was serialized to disk, only
    // `timed_expiration` may be available.
    expiration: Option<TimeTicks>,
    timed_expiration: Option<Time>,
}

impl fmt::Debug for Base {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // `DnsQueryType` has no `Debug`, so the query type is shown by its
        // value.
        f.debug_struct("Base")
            .field("domain_name", &self.domain_name)
            .field("query_type", &self.query_type.value())
            .field("result_type", &self.result_type)
            .field("source", &self.source)
            .field("expiration", &self.expiration)
            .field("timed_expiration", &self.timed_expiration)
            .finish()
    }
}

/// The accessors that the base class has, which every result has.
pub trait ResultFields {
    /// The fields of the base class.
    fn base(&self) -> &Base;

    /// The domain name, in dotted form.
    fn domain_name(&self) -> &str {
        &self.base().domain_name
    }

    /// The query type.
    fn query_type(&self) -> DnsQueryType {
        self.base().query_type
    }

    /// The type of the result.
    fn result_type(&self) -> ResultType {
        self.base().result_type
    }

    /// Where the result came from.
    fn source(&self) -> Source {
        self.base().source
    }

    /// The expiration, on the monotonic clock. `None` if not known.
    fn expiration(&self) -> Option<TimeTicks> {
        self.base().expiration
    }

    /// The expiration, on the system clock. `None` if not cacheable.
    fn timed_expiration(&self) -> Option<Time> {
        self.base().timed_expiration
    }
}

/// `HostResolverInternalDataResult`: the endpoints, strings and hostnames of a
/// result.
#[derive(Clone, Debug, PartialEq)]
pub struct HostResolverInternalDataResult {
    base: Base,
    endpoints: Vec<IPEndPoint>,
    strings: Vec<String>,
    hosts: Vec<HostPortPair>,
}

/// `HostResolverInternalMetadataResult`: the connection metadata of an HTTPS
/// record, and the address hints. An empty metadata result means that the
/// compatible HTTPS records had no metadata of use.
#[derive(Clone, Debug, PartialEq)]
pub struct HostResolverInternalMetadataResult {
    base: Base,
    // The C++ `std::multimap` in key order, with the equal keys in insertion
    // order. A `Vec` sorted by a stable sort has the same order and equality.
    metadatas: Vec<(HttpsRecordPriority, ConnectionEndpointMetadata)>,
    address_hints: AddressHintsMap,
}

/// `HostResolverInternalErrorResult`: a resolution error.
#[derive(Clone, Debug, PartialEq)]
pub struct HostResolverInternalErrorResult {
    base: Base,
    error: i32,
}

/// `HostResolverInternalAliasResult`: a CNAME, or an alias-type HTTPS record.
#[derive(Clone, Debug, PartialEq)]
pub struct HostResolverInternalAliasResult {
    base: Base,
    alias_target: String,
}

/// `HostResolverInternalResult`: one of the four kinds of result.
#[derive(Clone, Debug, PartialEq)]
pub enum HostResolverInternalResult {
    Data(HostResolverInternalDataResult),
    Metadata(HostResolverInternalMetadataResult),
    Error(HostResolverInternalErrorResult),
    Alias(HostResolverInternalAliasResult),
}

impl ResultFields for HostResolverInternalDataResult {
    fn base(&self) -> &Base {
        &self.base
    }
}

impl ResultFields for HostResolverInternalMetadataResult {
    fn base(&self) -> &Base {
        &self.base
    }
}

impl ResultFields for HostResolverInternalErrorResult {
    fn base(&self) -> &Base {
        &self.base
    }
}

impl ResultFields for HostResolverInternalAliasResult {
    fn base(&self) -> &Base {
        &self.base
    }
}

impl ResultFields for HostResolverInternalResult {
    fn base(&self) -> &Base {
        match self {
            Self::Data(result) => &result.base,
            Self::Metadata(result) => &result.base,
            Self::Error(result) => &result.base,
            Self::Alias(result) => &result.base,
        }
    }
}

/// `MaybeCanonicalizeName`: the canonical form of `domain_name` if it is a
/// host name, and `domain_name` unchanged if it cannot be canonicalized or is
/// an IP address.
fn maybe_canonicalize_name(idna: &dyn Idna, domain_name: String) -> String {
    let bytes = domain_name.as_bytes();
    let length = i32::try_from(bytes.len()).unwrap_or(i32::MAX);
    let mut canonicalized: Vec<u8> = Vec::new();
    let mut output = StdStringCanonOutput::new(&mut canonicalized);
    let mut host_info = CanonHostInfo::default();
    canonicalize_host_verbose(
        idna,
        bytes,
        &Component::new(0, length),
        &mut output,
        &mut host_info,
    );

    if host_info.family != Family::Neutral {
        return domain_name;
    }
    output.complete();
    drop(output);
    // Canonical hosts are ASCII. Any other output is dropped in favour of the
    // name as given, rather than changed.
    String::from_utf8(canonicalized).unwrap_or(domain_name)
}

/// `QueryTypeFromValue` and `ToValue` of the query type: the name in
/// `DNS_QUERY_TYPES`.
fn query_type_to_str(query_type: DnsQueryType) -> &'static str {
    DNS_QUERY_TYPES
        .iter()
        .find(|(candidate, _)| *candidate == query_type)
        .map_or("", |(_, name)| name)
}

fn query_type_from_value(value: &Value) -> Option<DnsQueryType> {
    let name = value.as_str()?;
    DNS_QUERY_TYPES
        .iter()
        .find(|(_, candidate)| *candidate == name)
        .map(|(query_type, _)| *query_type)
}

fn type_to_value(result_type: ResultType) -> Value {
    Value::from(match result_type {
        ResultType::Data => "data",
        ResultType::Metadata => "metadata",
        ResultType::Error => "error",
        ResultType::Alias => "alias",
    })
}

fn type_from_value(value: &Value) -> Option<ResultType> {
    match value.as_str()? {
        "data" => Some(ResultType::Data),
        "metadata" => Some(ResultType::Metadata),
        "error" => Some(ResultType::Error),
        "alias" => Some(ResultType::Alias),
        _ => None,
    }
}

fn source_to_value(source: Source) -> Value {
    Value::from(match source {
        Source::Dns => "dns",
        Source::Hosts => "hosts",
        Source::Unknown => "unknown",
    })
}

fn source_from_value(value: &Value) -> Option<Source> {
    match value.as_str()? {
        "dns" => Some(Source::Dns),
        "hosts" => Some(Source::Hosts),
        "unknown" => Some(Source::Unknown),
        _ => None,
    }
}

/// `ValidateValueBaseDict` and the base constructor from a dict. The dict is
/// read only if it is valid. The domain name is taken as it is, without
/// canonicalization, as the C++ does.
fn base_from_dict(dict: &Dict, require_timed_expiration: bool) -> Option<Base> {
    let domain_name = dict.get(VALUE_DOMAIN_NAME_KEY)?.as_str()?.to_string();
    let query_type = query_type_from_value(dict.get(VALUE_QUERY_TYPE_KEY)?)?;
    let result_type = type_from_value(dict.get(VALUE_TYPE_KEY)?)?;
    let source = source_from_value(dict.get(VALUE_SOURCE_KEY)?)?;

    let timed_expiration = match dict.get(VALUE_TIMED_EXPIRATION_KEY) {
        None if require_timed_expiration => return None,
        None => None,
        Some(value) => Some(value_to_time(value)?),
    };

    Some(Base {
        domain_name,
        query_type,
        result_type,
        source,
        expiration: None,
        timed_expiration,
    })
}

/// The `ToValueBaseDict` of the base class. `expiration` is not serialized, as
/// it is a `TimeTicks`.
fn base_to_dict(base: &Base) -> Dict {
    let mut dict = Dict::new();
    dict.insert(
        VALUE_DOMAIN_NAME_KEY.to_string(),
        Value::from(base.domain_name.as_str()),
    );
    dict.insert(
        VALUE_QUERY_TYPE_KEY.to_string(),
        Value::from(query_type_to_str(base.query_type)),
    );
    dict.insert(VALUE_TYPE_KEY.to_string(), type_to_value(base.result_type));
    dict.insert(VALUE_SOURCE_KEY.to_string(), source_to_value(base.source));
    if let Some(timed_expiration) = base.timed_expiration {
        dict.insert(
            VALUE_TIMED_EXPIRATION_KEY.to_string(),
            time_to_value(timed_expiration),
        );
    }
    dict
}

/// `EndpointMetadataPairFromValue`.
fn endpoint_metadata_pair_from_value(
    value: &Value,
) -> Option<(HttpsRecordPriority, ConnectionEndpointMetadata)> {
    let dict = value.as_dict()?;
    let weight = dict.get(VALUE_METADATA_WEIGHT_KEY)?.as_int()?;
    let weight = HttpsRecordPriority::try_from(weight).ok()?;
    let metadata = ConnectionEndpointMetadata::from_value(dict.get(VALUE_METADATA_VALUE_KEY)?)?;
    Some((weight, metadata))
}

/// `EndpointMetadataPairToValue`.
fn endpoint_metadata_pair_to_value(
    pair: &(HttpsRecordPriority, ConnectionEndpointMetadata),
) -> Value {
    let mut dict = Dict::new();
    dict.insert(
        VALUE_METADATA_WEIGHT_KEY.to_string(),
        Value::Int(i32::from(pair.0)),
    );
    dict.insert(VALUE_METADATA_VALUE_KEY.to_string(), pair.1.to_value());
    Value::Dict(dict)
}

/// `HintAddressesFromValue`: a list of addresses of `expected_address_size`
/// bytes, as a sorted set.
fn hint_addresses_from_value(
    value: &Value,
    expected_address_size: usize,
) -> Option<BTreeSet<IPAddress>> {
    let list = value.as_list()?;
    let mut addresses = Vec::with_capacity(list.len());
    for address_value in list {
        let address = IPAddress::from_value(address_value)?;
        if address.size() != expected_address_size {
            return None;
        }
        addresses.push(address);
    }
    Some(addresses.into_iter().collect())
}

impl AddressHints {
    /// `AddressHints::FromValue`. Both hint lists must be present.
    pub fn from_value(value: &Value) -> Option<Self> {
        let dict = value.as_dict()?;
        let ipv4_value = dict.get(VALUE_IPV4_HINTS_KEY);
        let ipv6_value = dict.get(VALUE_IPV6_HINTS_KEY);
        let (Some(ipv4_value), Some(ipv6_value)) = (ipv4_value, ipv6_value) else {
            return None;
        };

        let ipv4_hints = hint_addresses_from_value(ipv4_value, IPAddress::IPV4_ADDRESS_SIZE);
        let ipv6_hints = hint_addresses_from_value(ipv6_value, IPAddress::IPV6_ADDRESS_SIZE);
        Some(Self {
            ipv4_hints: ipv4_hints?,
            ipv6_hints: ipv6_hints?,
        })
    }

    /// `AddressHints::ToValue`.
    pub fn to_value(&self) -> Value {
        let mut dict = Dict::new();
        dict.insert(
            VALUE_IPV4_HINTS_KEY.to_string(),
            Value::List(self.ipv4_hints.iter().map(IPAddress::to_value).collect()),
        );
        dict.insert(
            VALUE_IPV6_HINTS_KEY.to_string(),
            Value::List(self.ipv6_hints.iter().map(IPAddress::to_value).collect()),
        );
        Value::Dict(dict)
    }
}

impl HostResolverInternalResult {
    /// `HostResolverInternalResult::FromValue`: `None` if `value` is not a
    /// well-formed result of any kind.
    pub fn from_value(value: &Value, names: &dyn InterfaceNames, idna: &dyn Idna) -> Option<Self> {
        let dict = value.as_dict()?;
        let result_type = type_from_value(dict.get(VALUE_TYPE_KEY)?)?;
        match result_type {
            ResultType::Data => {
                HostResolverInternalDataResult::from_value(value, names).map(Self::Data)
            }
            ResultType::Metadata => {
                HostResolverInternalMetadataResult::from_value(value).map(Self::Metadata)
            }
            ResultType::Error => {
                HostResolverInternalErrorResult::from_value(value).map(Self::Error)
            }
            ResultType::Alias => {
                HostResolverInternalAliasResult::from_value(value, idna).map(Self::Alias)
            }
        }
    }

    /// `ToValue()` of the result, through `ToValue()` of its kind.
    pub fn to_value(&self, names: &dyn InterfaceNames) -> Value {
        match self {
            Self::Data(result) => result.to_value(names),
            Self::Metadata(result) => result.to_value(),
            Self::Error(result) => result.to_value(),
            Self::Alias(result) => result.to_value(),
        }
    }

    /// `AsData()`.
    ///
    /// # Panics
    ///
    /// If the result is not a data result. The C++ `CHECK_EQ` also fails.
    pub fn as_data(&self) -> &HostResolverInternalDataResult {
        match self {
            Self::Data(result) => result,
            _ => panic!("AsData() of a result that is not a data result"),
        }
    }

    /// `AsMetadata()`.
    ///
    /// # Panics
    ///
    /// If the result is not a metadata result.
    pub fn as_metadata(&self) -> &HostResolverInternalMetadataResult {
        match self {
            Self::Metadata(result) => result,
            _ => panic!("AsMetadata() of a result that is not a metadata result"),
        }
    }

    /// `AsError()`.
    ///
    /// # Panics
    ///
    /// If the result is not an error result.
    pub fn as_error(&self) -> &HostResolverInternalErrorResult {
        match self {
            Self::Error(result) => result,
            _ => panic!("AsError() of a result that is not an error result"),
        }
    }

    /// `AsAlias()`.
    ///
    /// # Panics
    ///
    /// If the result is not an alias result.
    pub fn as_alias(&self) -> &HostResolverInternalAliasResult {
        match self {
            Self::Alias(result) => result,
            _ => panic!("AsAlias() of a result that is not an alias result"),
        }
    }

    /// `AsData()` for a mutable result.
    ///
    /// # Panics
    ///
    /// If the result is not a data result.
    pub fn as_data_mut(&mut self) -> &mut HostResolverInternalDataResult {
        match self {
            Self::Data(result) => result,
            _ => panic!("AsData() of a result that is not a data result"),
        }
    }

    /// `Clone()`. The C++ CHECKs that the result has a timed expiration, unless
    /// it is an error. The C++ clone is made through the constructors, which
    /// canonicalize the names again, so the names of the clone are
    /// canonicalized with `idna` here too.
    ///
    /// # Panics
    ///
    /// If the result is not an error result and has no timed expiration.
    pub fn clone_result(&self, idna: &dyn Idna) -> Self {
        if self.result_type() != ResultType::Error {
            assert!(
                self.timed_expiration().is_some(),
                "Clone() needs a timed expiration"
            );
        }
        let mut copy = self.clone();
        let base = match &mut copy {
            Self::Data(result) => &mut result.base,
            Self::Metadata(result) => &mut result.base,
            Self::Error(result) => &mut result.base,
            Self::Alias(result) => &mut result.base,
        };
        base.domain_name = maybe_canonicalize_name(idna, std::mem::take(&mut base.domain_name));
        if let Self::Alias(alias) = &mut copy {
            alias.alias_target =
                maybe_canonicalize_name(idna, std::mem::take(&mut alias.alias_target));
        }
        copy
    }
}

impl HostResolverInternalDataResult {
    /// `HostResolverInternalDataResult(domain_name, query_type, expiration,
    /// timed_expiration, source, endpoints, strings, hosts)`. `domain_name` is
    /// in dotted form and is canonicalized with `idna`.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        idna: &dyn Idna,
        domain_name: String,
        query_type: DnsQueryType,
        expiration: Option<TimeTicks>,
        timed_expiration: Time,
        source: Source,
        endpoints: Vec<IPEndPoint>,
        strings: Vec<String>,
        hosts: Vec<HostPortPair>,
    ) -> Self {
        debug_assert!(!endpoints.is_empty() || !strings.is_empty() || !hosts.is_empty());
        Self {
            base: new_base(
                idna,
                domain_name,
                query_type,
                expiration,
                Some(timed_expiration),
                ResultType::Data,
                source,
            ),
            endpoints,
            strings,
            hosts,
        }
    }

    /// `HostResolverInternalDataResult::FromValue`. `None` unless `value` is a
    /// valid data result, with the type `data`.
    pub fn from_value(value: &Value, names: &dyn InterfaceNames) -> Option<Self> {
        let dict = value.as_dict()?;
        let base = base_from_dict(dict, true)?;
        if base.result_type != ResultType::Data {
            return None;
        }

        let mut endpoints = Vec::new();
        for endpoint_value in dict.get(VALUE_ENDPOINTS_KEY)?.as_list()? {
            endpoints.push(IPEndPoint::from_value(endpoint_value, names)?);
        }

        let mut strings = Vec::new();
        for string_value in dict.get(VALUE_STRINGS_KEY)?.as_list()? {
            strings.push(string_value.as_str()?.to_string());
        }

        let mut hosts = Vec::new();
        for host_value in dict.get(VALUE_HOSTS_KEY)?.as_list()? {
            hosts.push(HostPortPair::from_value(host_value)?);
        }

        Some(Self {
            base,
            endpoints,
            strings,
            hosts,
        })
    }

    /// `ToValue()` of a data result.
    pub fn to_value(&self, names: &dyn InterfaceNames) -> Value {
        let mut dict = base_to_dict(&self.base);

        dict.insert(
            VALUE_ENDPOINTS_KEY.to_string(),
            Value::List(
                self.endpoints
                    .iter()
                    .map(|endpoint| endpoint.to_value(names))
                    .collect(),
            ),
        );
        dict.insert(
            VALUE_STRINGS_KEY.to_string(),
            Value::List(
                self.strings
                    .iter()
                    .map(|s| Value::from(s.as_str()))
                    .collect(),
            ),
        );
        dict.insert(
            VALUE_HOSTS_KEY.to_string(),
            Value::List(self.hosts.iter().map(HostPortPair::to_value).collect()),
        );

        Value::Dict(dict)
    }

    /// The endpoints. `HostResolver::ResolveHostRequest::GetEndpointResults()`
    /// has the `ip_endpoints` of each endpoint.
    pub fn endpoints(&self) -> &[IPEndPoint] {
        &self.endpoints
    }

    /// Replaces the endpoints.
    pub fn set_endpoints(&mut self, endpoints: Vec<IPEndPoint>) {
        self.endpoints = endpoints;
    }

    /// The strings, as `HostResolver::ResolveHostRequest::GetTextResults()`.
    pub fn strings(&self) -> &[String] {
        &self.strings
    }

    /// Replaces the strings.
    pub fn set_strings(&mut self, strings: Vec<String>) {
        self.strings = strings;
    }

    /// The hostnames, as `HostResolver::ResolveHostRequest::GetHostnameResults()`.
    pub fn hosts(&self) -> &[HostPortPair] {
        &self.hosts
    }

    /// Replaces the hostnames.
    pub fn set_hosts(&mut self, hosts: Vec<HostPortPair>) {
        self.hosts = hosts;
    }

    /// `Clone()` of the data result, through the enum.
    ///
    /// # Panics
    ///
    /// If the result has no timed expiration.
    pub fn clone_result(&self, idna: &dyn Idna) -> HostResolverInternalResult {
        HostResolverInternalResult::Data(self.clone()).clone_result(idna)
    }
}

impl HostResolverInternalMetadataResult {
    /// `HostResolverInternalMetadataResult(domain_name, query_type, expiration,
    /// timed_expiration, source, metadatas, address_hints)`. `metadatas` may be
    /// given in any order; they are kept in key order, with equal keys in the
    /// order given.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        idna: &dyn Idna,
        domain_name: String,
        query_type: DnsQueryType,
        expiration: Option<TimeTicks>,
        timed_expiration: Time,
        source: Source,
        metadatas: Vec<(HttpsRecordPriority, ConnectionEndpointMetadata)>,
        address_hints: AddressHintsMap,
    ) -> Self {
        let mut metadatas = metadatas;
        metadatas.sort_by_key(|(priority, _)| *priority);
        Self {
            base: new_base(
                idna,
                domain_name,
                query_type,
                expiration,
                Some(timed_expiration),
                ResultType::Metadata,
                source,
            ),
            metadatas,
            address_hints,
        }
    }

    /// `HostResolverInternalMetadataResult::FromValue`. `None` unless `value` is
    /// a valid metadata result. A missing `address_hints` key is accepted, as in
    /// values serialized before address hints existed.
    pub fn from_value(value: &Value) -> Option<Self> {
        let dict = value.as_dict()?;
        let base = base_from_dict(dict, true)?;
        if base.result_type != ResultType::Metadata {
            return None;
        }

        let mut metadatas = Vec::new();
        for metadata_value in dict.get(VALUE_METADATAS_KEY)?.as_list()? {
            metadatas.push(endpoint_metadata_pair_from_value(metadata_value)?);
        }
        // The C++ inserts into a multimap, which keeps equal keys in order.
        metadatas.sort_by_key(|(priority, _)| *priority);

        let mut address_hints = AddressHintsMap::new();
        if let Some(hints_value) = dict.get(VALUE_ADDRESS_HINTS_KEY) {
            for (target_name, target_hints_value) in hints_value.as_dict()? {
                let hints = AddressHints::from_value(target_hints_value)?;
                address_hints.insert(target_name.clone(), hints);
            }
        }

        Some(Self {
            base,
            metadatas,
            address_hints,
        })
    }

    /// `ToValue()` of a metadata result.
    pub fn to_value(&self) -> Value {
        let mut dict = base_to_dict(&self.base);

        dict.insert(
            VALUE_METADATAS_KEY.to_string(),
            Value::List(
                self.metadatas
                    .iter()
                    .map(endpoint_metadata_pair_to_value)
                    .collect(),
            ),
        );

        let mut address_hints_dict = Dict::new();
        for (target_name, hints) in &self.address_hints {
            address_hints_dict.insert(target_name.clone(), hints.to_value());
        }
        dict.insert(
            VALUE_ADDRESS_HINTS_KEY.to_string(),
            Value::Dict(address_hints_dict),
        );

        Value::Dict(dict)
    }

    /// The metadata, in key order.
    pub fn metadatas(&self) -> &[(HttpsRecordPriority, ConnectionEndpointMetadata)] {
        &self.metadatas
    }

    /// The address hints, keyed by the canonical target name.
    pub fn address_hints(&self) -> &AddressHintsMap {
        &self.address_hints
    }

    /// `Clone()` of the metadata result, through the enum.
    ///
    /// # Panics
    ///
    /// If the result has no timed expiration.
    pub fn clone_result(&self, idna: &dyn Idna) -> HostResolverInternalResult {
        HostResolverInternalResult::Metadata(self.clone()).clone_result(idna)
    }
}

impl HostResolverInternalErrorResult {
    /// `HostResolverInternalErrorResult(domain_name, query_type, expiration,
    /// timed_expiration, source, error)`. `timed_expiration` is `None` for
    /// errors that must not be cached.
    pub fn new(
        idna: &dyn Idna,
        domain_name: String,
        query_type: DnsQueryType,
        expiration: Option<TimeTicks>,
        timed_expiration: Option<Time>,
        source: Source,
        error: i32,
    ) -> Self {
        Self {
            base: new_base(
                idna,
                domain_name,
                query_type,
                expiration,
                timed_expiration,
                ResultType::Error,
                source,
            ),
            error,
        }
    }

    /// `HostResolverInternalErrorResult::FromValue`. `None` unless `value` is a
    /// valid error result, with the type `error`.
    pub fn from_value(value: &Value) -> Option<Self> {
        let dict = value.as_dict()?;
        let base = base_from_dict(dict, false)?;
        if base.result_type != ResultType::Error {
            return None;
        }
        let error = dict.get(VALUE_ERROR_KEY)?.as_int()?;
        Some(Self { base, error })
    }

    /// `ToValue()` of an error result.
    pub fn to_value(&self) -> Value {
        let mut dict = base_to_dict(&self.base);
        dict.insert(VALUE_ERROR_KEY.to_string(), Value::Int(self.error));
        Value::Dict(dict)
    }

    /// The error code, a `net::Error`.
    pub fn error(&self) -> i32 {
        self.error
    }

    /// `Clone()` of the error result, through the enum.
    pub fn clone_result(&self, idna: &dyn Idna) -> HostResolverInternalResult {
        HostResolverInternalResult::Error(self.clone()).clone_result(idna)
    }
}

impl HostResolverInternalAliasResult {
    /// `HostResolverInternalAliasResult(domain_name, query_type, expiration,
    /// timed_expiration, source, alias_target)`. Both names are canonicalized
    /// with `idna`.
    pub fn new(
        idna: &dyn Idna,
        domain_name: String,
        query_type: DnsQueryType,
        expiration: Option<TimeTicks>,
        timed_expiration: Time,
        source: Source,
        alias_target: String,
    ) -> Self {
        let alias_target = maybe_canonicalize_name(idna, alias_target);
        debug_assert!(!alias_target.is_empty());
        Self {
            base: new_base(
                idna,
                domain_name,
                query_type,
                expiration,
                Some(timed_expiration),
                ResultType::Alias,
                source,
            ),
            alias_target,
        }
    }

    /// `HostResolverInternalAliasResult::FromValue`. `None` unless `value` is a
    /// valid alias result. The target is canonicalized with `idna`.
    pub fn from_value(value: &Value, idna: &dyn Idna) -> Option<Self> {
        let dict = value.as_dict()?;
        let base = base_from_dict(dict, true)?;
        if base.result_type != ResultType::Alias {
            return None;
        }
        let target = dict.get(VALUE_ALIAS_TARGET_KEY)?.as_str()?.to_string();
        Some(Self {
            base,
            alias_target: maybe_canonicalize_name(idna, target),
        })
    }

    /// `ToValue()` of an alias result.
    pub fn to_value(&self) -> Value {
        let mut dict = base_to_dict(&self.base);
        dict.insert(
            VALUE_ALIAS_TARGET_KEY.to_string(),
            Value::from(self.alias_target.as_str()),
        );
        Value::Dict(dict)
    }

    /// The alias target, in dotted form.
    pub fn alias_target(&self) -> &str {
        &self.alias_target
    }

    /// `Clone()` of the alias result, through the enum.
    ///
    /// # Panics
    ///
    /// If the result has no timed expiration.
    pub fn clone_result(&self, idna: &dyn Idna) -> HostResolverInternalResult {
        HostResolverInternalResult::Alias(self.clone()).clone_result(idna)
    }
}

/// The base constructor: canonicalizes the domain name.
fn new_base(
    idna: &dyn Idna,
    domain_name: String,
    query_type: DnsQueryType,
    expiration: Option<TimeTicks>,
    timed_expiration: Option<Time>,
    result_type: ResultType,
    source: Source,
) -> Base {
    let domain_name = maybe_canonicalize_name(idna, domain_name);
    debug_assert!(!domain_name.is_empty());
    // If `expiration` has a value, `timed_expiration` must too.
    debug_assert!(expiration.is_none() || timed_expiration.is_some());
    Base {
        domain_name,
        query_type,
        result_type,
        source,
        expiration,
        timed_expiration,
    }
}
