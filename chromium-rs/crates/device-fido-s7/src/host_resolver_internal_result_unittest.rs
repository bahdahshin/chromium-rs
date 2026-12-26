// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/host_resolver_internal_result_unittest.cc`.

use chromium_base::time::{Time, TimeTicks};
use chromium_base::value::{Dict, JsonOptions, Value};
use net_base_s1::ip_address::IPAddress;
use net_base_s2::host_port_pair::HostPortPair;
use net_base_s2::ip_endpoint::{IPEndPoint, InterfaceNames};
use net_base_s2::net_error_list::{ERR_DNS_SERVER_FAILURE, ERR_NAME_NOT_RESOLVED};
use net_base_s5::connection_endpoint_metadata::ConnectionEndpointMetadata;
use net_dns_s1::dns_query_type::DnsQueryType;
use third_party_api::icu::Idna;

use crate::host_resolver_internal_result::{
    AddressHints, AddressHintsMap, HostResolverInternalAliasResult, HostResolverInternalDataResult,
    HostResolverInternalErrorResult, HostResolverInternalMetadataResult,
    HostResolverInternalResult, ResultFields, ResultType, Source,
};

/// The IDNA service. The names in these tests are ASCII, which needs no IDNA
/// mapping, so the service is never asked for a mapping.
struct NoIdna;

impl Idna for NoIdna {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

/// The interface names. The endpoints in these tests have no scope ID.
struct NoNames;

impl InterfaceNames for NoNames {
    fn name_to_index(&self, _name: &str) -> u32 {
        0
    }

    fn index_to_name(&self, _index: u32) -> Option<String> {
        None
    }
}

fn json(text: &str) -> Value {
    Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS)
        .expect("the test JSON is well-formed")
}

fn endpoint(a: u8, b: u8, c: u8, d: u8, port: u16) -> IPEndPoint {
    IPEndPoint::new(IPAddress::from_ipv4(a, b, c, d), port, None)
}

fn data_result() -> HostResolverInternalDataResult {
    HostResolverInternalDataResult::new(
        &NoIdna,
        "domain.test".to_string(),
        DnsQueryType::Aaaa,
        Some(TimeTicks::default()),
        Time::default(),
        Source::Dns,
        vec![endpoint(2, 2, 2, 2, 46)],
        vec!["foo".to_string(), "bar".to_string()],
        vec![HostPortPair::new("anotherdomain.test", 112)],
    )
}

fn set_key(value: &mut Value, key: &str, new_value: Value) {
    if let Some(dict) = value.as_dict_mut() {
        dict.insert(key.to_string(), new_value);
    }
}

fn remove_key(value: &mut Value, key: &str) -> bool {
    match value.as_dict_mut() {
        Some(dict) => dict.remove(key).is_some(),
        None => false,
    }
}

fn first_list_element_mut<'a>(value: &'a mut Value, key: &str) -> Option<&'a mut Value> {
    match value.as_dict_mut()?.get_mut(key)? {
        Value::List(list) => list.first_mut(),
        _ => None,
    }
}

fn first_list_element_of_dict_mut<'a>(
    value: &'a mut Value,
    key: &str,
    inner_key: &str,
) -> Option<&'a mut Value> {
    let list_element = first_list_element_mut(value, key)?;
    list_element.as_dict_mut()?.get_mut(inner_key)
}

#[test]
fn deserialize_malformed_value() {
    assert!(
        HostResolverInternalResult::from_value(&Value::Bool(false), &NoNames, &NoIdna).is_none()
    );

    let missing_type = Value::Dict(Dict::new());
    assert!(HostResolverInternalResult::from_value(&missing_type, &NoNames, &NoIdna).is_none());

    let mut bad_type = Value::Dict(Dict::new());
    set_key(&mut bad_type, "type", Value::from("foo"));
    assert!(HostResolverInternalResult::from_value(&bad_type, &NoNames, &NoIdna).is_none());
}

#[test]
fn data_result_test() {
    let result = data_result();

    assert_eq!(result.domain_name(), "domain.test");
    assert_eq!(result.query_type().value(), DnsQueryType::Aaaa.value());
    assert_eq!(result.result_type(), ResultType::Data);
    assert_eq!(result.source(), Source::Dns);
    assert_eq!(result.expiration(), Some(TimeTicks::default()));
    assert_eq!(result.timed_expiration(), Some(Time::default()));

    let wrapped = HostResolverInternalResult::Data(result.clone());
    assert_eq!(wrapped.as_data(), &result);

    assert_eq!(result.endpoints(), &[endpoint(2, 2, 2, 2, 46)][..]);
    assert_eq!(
        result.strings(),
        &["foo".to_string(), "bar".to_string()][..]
    );
    assert_eq!(
        result.hosts(),
        &[HostPortPair::new("anotherdomain.test", 112)][..]
    );
}

#[test]
fn clone_data_result() {
    let result = data_result();

    let copy = result.clone_result(&NoIdna);
    assert_eq!(copy.domain_name(), "domain.test");
    assert_eq!(copy.query_type().value(), DnsQueryType::Aaaa.value());
    assert_eq!(copy.result_type(), ResultType::Data);
    assert_eq!(copy.source(), Source::Dns);
    assert_eq!(copy.expiration(), Some(TimeTicks::default()));
    assert_eq!(copy.timed_expiration(), Some(Time::default()));
    assert_eq!(copy.as_data().endpoints(), &[endpoint(2, 2, 2, 2, 46)][..]);
    assert_eq!(
        copy.as_data().strings(),
        &["foo".to_string(), "bar".to_string()][..]
    );
    assert_eq!(
        copy.as_data().hosts(),
        &[HostPortPair::new("anotherdomain.test", 112)][..]
    );
}

#[test]
fn clone_canonicalizes_names_as_the_constructors_do() {
    // A result read from a value keeps its name as it is. The C++ clone goes
    // through the constructor, which canonicalizes the name.
    let mut value = data_result().to_value(&NoNames);
    set_key(&mut value, "domain_name", Value::from("Domain.TEST"));
    let result = HostResolverInternalResult::from_value(&value, &NoNames, &NoIdna)
        .expect("the value is well-formed");
    assert_eq!(result.domain_name(), "Domain.TEST");
    assert_eq!(result.clone_result(&NoIdna).domain_name(), "domain.test");
}

#[test]
fn roundtrip_data_result_through_serialization() {
    let result = data_result();

    let value = result.to_value(&NoNames);
    let deserialized = HostResolverInternalResult::from_value(&value, &NoNames, &NoIdna)
        .expect("a serialized data result is well-formed");
    assert_eq!(deserialized.result_type(), ResultType::Data);

    // The deserialized result is the same as the original, except that the
    // non-timed expiration is missing.
    let expected = HostResolverInternalDataResult::new(
        &NoIdna,
        result.domain_name().to_string(),
        result.query_type(),
        None,
        result.timed_expiration().unwrap_or_default(),
        result.source(),
        result.endpoints().to_vec(),
        result.strings().to_vec(),
        result.hosts().to_vec(),
    );
    assert_eq!(deserialized.as_data(), &expected);
}

#[test]
fn serialize_data_result() {
    let value = data_result().to_value(&NoNames);

    let expected = json(
        r#"
        {
          "domain_name": "domain.test",
          "endpoints": [
            {
              "address": "2.2.2.2",
              "port": 46
            }
          ],
          "hosts": [
            {
              "host": "anotherdomain.test",
              "port": 112
            }
          ],
          "query_type": "AAAA",
          "source": "dns",
          "strings": [
            "foo",
            "bar"
          ],
          "timed_expiration": "0",
          "type": "data"
        }
        "#,
    );
    assert_eq!(value, expected);
}

#[test]
fn deserialize_malformed_data_value() {
    let valid_value = data_result().to_value(&NoNames);
    assert!(HostResolverInternalDataResult::from_value(&valid_value, &NoNames).is_some());

    let mut missing_domain = valid_value.clone();
    assert!(remove_key(&mut missing_domain, "domain_name"));
    assert!(HostResolverInternalDataResult::from_value(&missing_domain, &NoNames).is_none());

    let mut missing_qtype = valid_value.clone();
    assert!(remove_key(&mut missing_qtype, "query_type"));
    assert!(HostResolverInternalDataResult::from_value(&missing_qtype, &NoNames).is_none());
    let mut unknown_qtype = valid_value.clone();
    set_key(&mut unknown_qtype, "query_type", Value::from("foo"));
    assert!(HostResolverInternalDataResult::from_value(&unknown_qtype, &NoNames).is_none());

    let mut missing_value_type = valid_value.clone();
    assert!(remove_key(&mut missing_value_type, "type"));
    assert!(HostResolverInternalDataResult::from_value(&missing_value_type, &NoNames).is_none());
    let mut unknown_value_type = valid_value.clone();
    set_key(&mut unknown_value_type, "type", Value::from("foo"));
    assert!(HostResolverInternalDataResult::from_value(&unknown_value_type, &NoNames).is_none());

    let mut missing_source = valid_value.clone();
    assert!(remove_key(&mut missing_source, "source"));
    assert!(HostResolverInternalDataResult::from_value(&missing_source, &NoNames).is_none());
    let mut unknown_source = valid_value.clone();
    set_key(&mut unknown_source, "source", Value::from("foo"));
    assert!(HostResolverInternalDataResult::from_value(&unknown_source, &NoNames).is_none());

    let mut missing_expiration = valid_value.clone();
    assert!(remove_key(&mut missing_expiration, "timed_expiration"));
    assert!(HostResolverInternalDataResult::from_value(&missing_expiration, &NoNames).is_none());
    let mut invalid_expiration = valid_value.clone();
    set_key(
        &mut invalid_expiration,
        "timed_expiration",
        Value::from("foo"),
    );
    assert!(HostResolverInternalDataResult::from_value(&invalid_expiration, &NoNames).is_none());

    let mut missing_endpoints = valid_value.clone();
    assert!(remove_key(&mut missing_endpoints, "endpoints"));
    assert!(HostResolverInternalDataResult::from_value(&missing_endpoints, &NoNames).is_none());
    let mut invalid_endpoint = valid_value.clone();
    if let Some(element) = first_list_element_mut(&mut invalid_endpoint, "endpoints") {
        *element = Value::from("foo");
    }
    assert!(HostResolverInternalDataResult::from_value(&invalid_endpoint, &NoNames).is_none());

    let mut missing_strings = valid_value.clone();
    assert!(remove_key(&mut missing_strings, "strings"));
    assert!(HostResolverInternalDataResult::from_value(&missing_strings, &NoNames).is_none());
    let mut invalid_string = valid_value.clone();
    if let Some(element) = first_list_element_mut(&mut invalid_string, "strings") {
        *element = Value::Int(5);
    }
    assert!(HostResolverInternalDataResult::from_value(&invalid_string, &NoNames).is_none());

    let mut missing_hosts = valid_value.clone();
    assert!(remove_key(&mut missing_hosts, "hosts"));
    assert!(HostResolverInternalDataResult::from_value(&missing_hosts, &NoNames).is_none());
    let mut invalid_hosts = valid_value.clone();
    if let Some(element) = first_list_element_mut(&mut invalid_hosts, "hosts") {
        *element = Value::from("foo");
    }
    assert!(HostResolverInternalDataResult::from_value(&invalid_hosts, &NoNames).is_none());
}

fn metadata_pair() -> ConnectionEndpointMetadata {
    ConnectionEndpointMetadata::new(
        vec!["http/1.1".to_string(), "h3".to_string()],
        vec![0x01, 0x13],
        "target.test".to_string(),
    )
}

fn address_hints_for(target: &str, ipv4: &[IPAddress], ipv6: &[IPAddress]) -> AddressHintsMap {
    let mut map = AddressHintsMap::new();
    map.insert(
        target.to_string(),
        AddressHints {
            ipv4_hints: ipv4.iter().cloned().collect(),
            ipv6_hints: ipv6.iter().cloned().collect(),
        },
    );
    map
}

fn ipv6(text: &str) -> IPAddress {
    IPAddress::from_ip_literal(text).expect("the test IPv6 literal is valid")
}

fn metadata_result(
    domain: &str,
    priority: u16,
    metadata: ConnectionEndpointMetadata,
    hints: AddressHintsMap,
) -> HostResolverInternalMetadataResult {
    HostResolverInternalMetadataResult::new(
        &NoIdna,
        domain.to_string(),
        DnsQueryType::Https,
        Some(TimeTicks::default()),
        Time::default(),
        Source::Dns,
        vec![(priority, metadata)],
        hints,
    )
}

#[test]
fn metadata_result_test() {
    let metadata = metadata_pair();
    let hints = address_hints_for(
        "target.test",
        &[IPAddress::from_ipv4(192, 0, 2, 1)],
        &[ipv6("2001:db8::1")],
    );
    let result = metadata_result("domain1.test", 4, metadata.clone(), hints.clone());

    assert_eq!(result.domain_name(), "domain1.test");
    assert_eq!(result.query_type().value(), DnsQueryType::Https.value());
    assert_eq!(result.result_type(), ResultType::Metadata);
    assert_eq!(result.source(), Source::Dns);
    assert_eq!(result.expiration(), Some(TimeTicks::default()));
    assert_eq!(result.timed_expiration(), Some(Time::default()));

    let wrapped = HostResolverInternalResult::Metadata(result.clone());
    assert_eq!(wrapped.as_metadata(), &result);

    assert_eq!(result.metadatas(), &[(4, metadata)][..]);
    assert_eq!(result.address_hints(), &hints);
}

#[test]
fn clone_metadata_result() {
    let metadata = metadata_pair();
    let hints = address_hints_for(
        "target.test",
        &[IPAddress::from_ipv4(192, 0, 2, 1)],
        &[ipv6("2001:db8::1")],
    );
    let result = metadata_result("domain1.test", 4, metadata.clone(), hints.clone());

    let copy = result.clone_result(&NoIdna);
    assert_eq!(copy.domain_name(), "domain1.test");
    assert_eq!(copy.query_type().value(), DnsQueryType::Https.value());
    assert_eq!(copy.result_type(), ResultType::Metadata);
    assert_eq!(copy.source(), Source::Dns);
    assert_eq!(copy.expiration(), Some(TimeTicks::default()));
    assert_eq!(copy.timed_expiration(), Some(Time::default()));
    assert_eq!(copy.as_metadata().metadatas(), &[(4, metadata)][..]);
    assert_eq!(copy.as_metadata().address_hints(), &hints);
    assert_eq!(copy.as_metadata(), &result);
}

#[test]
fn metadata_result_equality_includes_hints() {
    let metadatas = vec![(
        4,
        ConnectionEndpointMetadata::new(vec!["h3".to_string()], vec![], "target.test".to_string()),
    )];
    let hints = address_hints_for("target.test", &[IPAddress::from_ipv4(192, 0, 2, 1)], &[]);

    let with_hints = HostResolverInternalMetadataResult::new(
        &NoIdna,
        "domain1.test".to_string(),
        DnsQueryType::Https,
        Some(TimeTicks::default()),
        Time::default(),
        Source::Dns,
        metadatas.clone(),
        hints.clone(),
    );
    let same_hints = HostResolverInternalMetadataResult::new(
        &NoIdna,
        "domain1.test".to_string(),
        DnsQueryType::Https,
        Some(TimeTicks::default()),
        Time::default(),
        Source::Dns,
        metadatas.clone(),
        hints,
    );
    let without_hints = HostResolverInternalMetadataResult::new(
        &NoIdna,
        "domain1.test".to_string(),
        DnsQueryType::Https,
        Some(TimeTicks::default()),
        Time::default(),
        Source::Dns,
        metadatas,
        AddressHintsMap::new(),
    );

    assert_eq!(with_hints, same_hints);
    assert!(with_hints != without_hints);
}

#[test]
fn roundtrip_metadata_result_through_serialization() {
    let metadata = ConnectionEndpointMetadata::new(
        vec!["http/1.1".to_string(), "h2".to_string(), "h3".to_string()],
        vec![0x01, 0x13, 0x15],
        "target1.test".to_string(),
    );
    let hints = address_hints_for(
        "target1.test",
        &[IPAddress::from_ipv4(192, 0, 2, 1)],
        &[ipv6("2001:db8::1")],
    );
    let result = metadata_result("domain2.test", 2, metadata.clone(), hints.clone());

    let value = result.to_value();
    let deserialized = HostResolverInternalResult::from_value(&value, &NoNames, &NoIdna)
        .expect("a serialized metadata result is well-formed");
    assert_eq!(deserialized.result_type(), ResultType::Metadata);

    let expected = HostResolverInternalMetadataResult::new(
        &NoIdna,
        "domain2.test".to_string(),
        DnsQueryType::Https,
        None,
        Time::default(),
        Source::Dns,
        vec![(2, metadata)],
        hints,
    );
    assert_eq!(deserialized.as_metadata(), &expected);
}

#[test]
fn serialize_metadata_result() {
    let metadata = ConnectionEndpointMetadata::new(
        vec!["http/1.1".to_string(), "h2".to_string(), "h3".to_string()],
        vec![0x01, 0x13, 0x15],
        "target1.test".to_string(),
    );
    let hints = address_hints_for("target1.test", &[IPAddress::from_ipv4(192, 0, 2, 1)], &[]);
    let result = metadata_result("domain2.test", 2, metadata, hints);
    let value = result.to_value();

    // Note that the `ech_config_list` base64 encodes to "ARMV".
    let expected = json(
        r#"
        {
          "address_hints": {
            "target1.test": {
              "ipv4_hints": ["192.0.2.1"],
              "ipv6_hints": []
            }
          },
          "domain_name": "domain2.test",
          "metadatas": [
            {
              "metadata_value":
              {
                "ech_config_list": "ARMV",
                "supported_protocol_alpns": ["http/1.1", "h2", "h3"],
                "target_name": "target1.test"
              },
              "metadata_weight": 2
            }
          ],
          "query_type": "HTTPS",
          "source": "dns",
          "timed_expiration": "0",
          "type": "metadata"
        }
        "#,
    );
    assert_eq!(value, expected);
}

fn valid_metadata_value() -> Value {
    let metadata = ConnectionEndpointMetadata::new(
        vec!["http/1.1".to_string(), "h2".to_string(), "h3".to_string()],
        vec![0x01, 0x13, 0x15],
        "target1.test".to_string(),
    );
    metadata_result("domain2.test", 2, metadata, AddressHintsMap::new()).to_value()
}

#[test]
fn deserialize_malformed_metadata_value() {
    let valid_value = valid_metadata_value();
    assert!(HostResolverInternalMetadataResult::from_value(&valid_value).is_some());

    let mut missing_domain = valid_value.clone();
    assert!(remove_key(&mut missing_domain, "domain_name"));
    assert!(HostResolverInternalMetadataResult::from_value(&missing_domain).is_none());

    let mut missing_qtype = valid_value.clone();
    assert!(remove_key(&mut missing_qtype, "query_type"));
    assert!(HostResolverInternalMetadataResult::from_value(&missing_qtype).is_none());
    let mut unknown_qtype = valid_value.clone();
    set_key(&mut unknown_qtype, "query_type", Value::from("foo"));
    assert!(HostResolverInternalMetadataResult::from_value(&unknown_qtype).is_none());

    let mut missing_value_type = valid_value.clone();
    assert!(remove_key(&mut missing_value_type, "type"));
    assert!(HostResolverInternalMetadataResult::from_value(&missing_value_type).is_none());
    let mut unknown_value_type = valid_value.clone();
    set_key(&mut unknown_value_type, "type", Value::from("foo"));
    assert!(HostResolverInternalMetadataResult::from_value(&unknown_value_type).is_none());

    let mut missing_source = valid_value.clone();
    assert!(remove_key(&mut missing_source, "source"));
    assert!(HostResolverInternalMetadataResult::from_value(&missing_source).is_none());
    let mut unknown_source = valid_value.clone();
    set_key(&mut unknown_source, "source", Value::from("foo"));
    assert!(HostResolverInternalMetadataResult::from_value(&unknown_source).is_none());

    let mut missing_expiration = valid_value.clone();
    assert!(remove_key(&mut missing_expiration, "timed_expiration"));
    assert!(HostResolverInternalMetadataResult::from_value(&missing_expiration).is_none());
    let mut invalid_expiration = valid_value.clone();
    set_key(
        &mut invalid_expiration,
        "timed_expiration",
        Value::from("foo"),
    );
    assert!(HostResolverInternalMetadataResult::from_value(&invalid_expiration).is_none());

    let mut missing_metadatas = valid_value.clone();
    assert!(remove_key(&mut missing_metadatas, "metadatas"));
    assert!(HostResolverInternalMetadataResult::from_value(&missing_metadatas).is_none());
    let mut invalid_metadatas = valid_value.clone();
    set_key(&mut invalid_metadatas, "metadatas", Value::Int(4));
    assert!(HostResolverInternalMetadataResult::from_value(&invalid_metadatas).is_none());

    let mut missing_weight = valid_value.clone();
    if let Some(dict) =
        first_list_element_mut(&mut missing_weight, "metadatas").and_then(Value::as_dict_mut)
    {
        assert!(dict.remove("metadata_weight").is_some());
    }
    assert!(HostResolverInternalMetadataResult::from_value(&missing_weight).is_none());
    let mut invalid_weight = valid_value.clone();
    if let Some(element) =
        first_list_element_of_dict_mut(&mut invalid_weight, "metadatas", "metadata_weight")
    {
        *element = Value::from("foo");
    }
    assert!(HostResolverInternalMetadataResult::from_value(&invalid_weight).is_none());

    let mut missing_value = valid_value.clone();
    if let Some(dict) =
        first_list_element_mut(&mut missing_value, "metadatas").and_then(Value::as_dict_mut)
    {
        assert!(dict.remove("metadata_value").is_some());
    }
    assert!(HostResolverInternalMetadataResult::from_value(&missing_value).is_none());
    let mut invalid_value = valid_value.clone();
    if let Some(element) =
        first_list_element_of_dict_mut(&mut invalid_value, "metadatas", "metadata_value")
    {
        *element = Value::from("foo");
    }
    assert!(HostResolverInternalMetadataResult::from_value(&invalid_value).is_none());
}

#[test]
fn deserialize_metadata_result_address_hints() {
    let valid_value = valid_metadata_value();
    assert!(HostResolverInternalMetadataResult::from_value(&valid_value).is_some());

    // Values serialized before address hints existed lack the key.
    let mut missing_hints = valid_value.clone();
    assert!(remove_key(&mut missing_hints, "address_hints"));
    assert!(HostResolverInternalMetadataResult::from_value(&missing_hints).is_some());

    let mut invalid_hints = valid_value.clone();
    set_key(&mut invalid_hints, "address_hints", Value::Int(4));
    assert!(HostResolverInternalMetadataResult::from_value(&invalid_hints).is_none());

    let with_hints = |hints_json: &str| {
        let mut value = valid_value.clone();
        set_key(&mut value, "address_hints", json(hints_json));
        value
    };
    assert!(HostResolverInternalMetadataResult::from_value(&with_hints(
        r#"{"target1.test":
            {"ipv4_hints": ["192.0.2.1"], "ipv6_hints": ["2001:db8::1"]}}"#
    ))
    .is_some());
    // Hints entry not a dict.
    assert!(HostResolverInternalMetadataResult::from_value(&with_hints(
        r#"{"target1.test": "foo"}"#
    ))
    .is_none());
    // Missing ipv6_hints list.
    assert!(HostResolverInternalMetadataResult::from_value(&with_hints(
        r#"{"target1.test": {"ipv4_hints": []}}"#
    ))
    .is_none());
    // Non-address hint.
    assert!(HostResolverInternalMetadataResult::from_value(&with_hints(
        r#"{"target1.test": {"ipv4_hints": ["foo"], "ipv6_hints": []}}"#
    ))
    .is_none());
    // IPv6 address in ipv4_hints.
    assert!(HostResolverInternalMetadataResult::from_value(&with_hints(
        r#"{"target1.test":
            {"ipv4_hints": ["2001:db8::1"], "ipv6_hints": []}}"#
    ))
    .is_none());
}

fn error_result(
    domain: &str,
    expiration: Option<TimeTicks>,
    timed_expiration: Option<Time>,
    source: Source,
    error: i32,
) -> HostResolverInternalErrorResult {
    HostResolverInternalErrorResult::new(
        &NoIdna,
        domain.to_string(),
        DnsQueryType::Ptr,
        expiration,
        timed_expiration,
        source,
        error,
    )
}

#[test]
fn error_result_test() {
    let result = error_result(
        "domain3.test",
        Some(TimeTicks::default()),
        Some(Time::default()),
        Source::Unknown,
        ERR_NAME_NOT_RESOLVED,
    );

    assert_eq!(result.domain_name(), "domain3.test");
    assert_eq!(result.query_type().value(), DnsQueryType::Ptr.value());
    assert_eq!(result.result_type(), ResultType::Error);
    assert_eq!(result.source(), Source::Unknown);
    assert_eq!(result.expiration(), Some(TimeTicks::default()));
    assert_eq!(result.timed_expiration(), Some(Time::default()));

    let wrapped = HostResolverInternalResult::Error(result.clone());
    assert_eq!(wrapped.as_error(), &result);

    assert_eq!(result.error(), ERR_NAME_NOT_RESOLVED);
}

#[test]
fn clone_error_result() {
    let result = error_result(
        "domain3.test",
        Some(TimeTicks::default()),
        Some(Time::default()),
        Source::Unknown,
        ERR_NAME_NOT_RESOLVED,
    );

    let copy = result.clone_result(&NoIdna);
    assert_eq!(copy.domain_name(), "domain3.test");
    assert_eq!(copy.query_type().value(), DnsQueryType::Ptr.value());
    assert_eq!(copy.result_type(), ResultType::Error);
    assert_eq!(copy.source(), Source::Unknown);
    assert_eq!(copy.expiration(), Some(TimeTicks::default()));
    assert_eq!(copy.timed_expiration(), Some(Time::default()));
    assert_eq!(copy.as_error().error(), ERR_NAME_NOT_RESOLVED);
}

#[test]
fn noncachable_error_result() {
    let result = error_result(
        "domain3.test",
        None,
        None,
        Source::Unknown,
        ERR_NAME_NOT_RESOLVED,
    );

    assert_eq!(result.domain_name(), "domain3.test");
    assert_eq!(result.query_type().value(), DnsQueryType::Ptr.value());
    assert_eq!(result.result_type(), ResultType::Error);
    assert_eq!(result.source(), Source::Unknown);
    assert_eq!(result.expiration(), None);
    assert_eq!(result.timed_expiration(), None);

    let wrapped = HostResolverInternalResult::Error(result.clone());
    assert_eq!(wrapped.as_error(), &result);

    assert_eq!(result.error(), ERR_NAME_NOT_RESOLVED);
}

#[test]
fn roundtrip_error_result_through_serialization() {
    let result = HostResolverInternalErrorResult::new(
        &NoIdna,
        "domain4.test".to_string(),
        DnsQueryType::A,
        Some(TimeTicks::default()),
        Some(Time::default()),
        Source::Dns,
        ERR_DNS_SERVER_FAILURE,
    );

    let value = result.to_value();
    let deserialized = HostResolverInternalResult::from_value(&value, &NoNames, &NoIdna)
        .expect("a serialized error result is well-formed");
    assert_eq!(deserialized.result_type(), ResultType::Error);

    let expected = HostResolverInternalErrorResult::new(
        &NoIdna,
        "domain4.test".to_string(),
        DnsQueryType::A,
        None,
        Some(Time::default()),
        Source::Dns,
        ERR_DNS_SERVER_FAILURE,
    );
    assert_eq!(deserialized.as_error(), &expected);
}

#[test]
fn serialize_error_result() {
    let result = HostResolverInternalErrorResult::new(
        &NoIdna,
        "domain4.test".to_string(),
        DnsQueryType::A,
        Some(TimeTicks::default()),
        Some(Time::default()),
        Source::Dns,
        ERR_DNS_SERVER_FAILURE,
    );
    let value = result.to_value();

    let expected = json(
        r#"
        {
          "domain_name": "domain4.test",
          "error": -817,
          "query_type": "A",
          "source": "dns",
          "timed_expiration": "0",
          "type": "error"
        }
        "#,
    );
    assert_eq!(value, expected);
}

#[test]
fn deserialize_malformed_error_value() {
    let valid_value = HostResolverInternalErrorResult::new(
        &NoIdna,
        "domain4.test".to_string(),
        DnsQueryType::A,
        Some(TimeTicks::default()),
        Some(Time::default()),
        Source::Dns,
        ERR_DNS_SERVER_FAILURE,
    )
    .to_value();
    assert!(HostResolverInternalErrorResult::from_value(&valid_value).is_some());

    let mut missing_domain = valid_value.clone();
    assert!(remove_key(&mut missing_domain, "domain_name"));
    assert!(HostResolverInternalErrorResult::from_value(&missing_domain).is_none());

    let mut missing_qtype = valid_value.clone();
    assert!(remove_key(&mut missing_qtype, "query_type"));
    assert!(HostResolverInternalErrorResult::from_value(&missing_qtype).is_none());
    let mut unknown_qtype = valid_value.clone();
    set_key(&mut unknown_qtype, "query_type", Value::from("foo"));
    assert!(HostResolverInternalErrorResult::from_value(&unknown_qtype).is_none());

    let mut missing_value_type = valid_value.clone();
    assert!(remove_key(&mut missing_value_type, "type"));
    assert!(HostResolverInternalErrorResult::from_value(&missing_value_type).is_none());
    let mut unknown_value_type = valid_value.clone();
    set_key(&mut unknown_value_type, "type", Value::from("foo"));
    assert!(HostResolverInternalErrorResult::from_value(&unknown_value_type).is_none());

    let mut missing_source = valid_value.clone();
    assert!(remove_key(&mut missing_source, "source"));
    assert!(HostResolverInternalErrorResult::from_value(&missing_source).is_none());
    let mut unknown_source = valid_value.clone();
    set_key(&mut unknown_source, "source", Value::from("foo"));
    assert!(HostResolverInternalErrorResult::from_value(&unknown_source).is_none());

    let mut invalid_expiration = valid_value.clone();
    set_key(
        &mut invalid_expiration,
        "timed_expiration",
        Value::from("foo"),
    );
    assert!(HostResolverInternalErrorResult::from_value(&invalid_expiration).is_none());

    let mut missing_error = valid_value.clone();
    assert!(remove_key(&mut missing_error, "error"));
    assert!(HostResolverInternalErrorResult::from_value(&missing_error).is_none());
    let mut invalid_error = valid_value.clone();
    set_key(&mut invalid_error, "error", Value::from("foo"));
    assert!(HostResolverInternalErrorResult::from_value(&invalid_error).is_none());
}

fn alias_result(domain: &str, target: &str) -> HostResolverInternalAliasResult {
    HostResolverInternalAliasResult::new(
        &NoIdna,
        domain.to_string(),
        DnsQueryType::Https,
        Some(TimeTicks::default()),
        Time::default(),
        Source::Dns,
        target.to_string(),
    )
}

#[test]
fn alias_result_test() {
    let result = alias_result("domain5.test", "alias_target.test");

    assert_eq!(result.domain_name(), "domain5.test");
    assert_eq!(result.query_type().value(), DnsQueryType::Https.value());
    assert_eq!(result.result_type(), ResultType::Alias);
    assert_eq!(result.source(), Source::Dns);
    assert_eq!(result.expiration(), Some(TimeTicks::default()));
    assert_eq!(result.timed_expiration(), Some(Time::default()));

    let wrapped = HostResolverInternalResult::Alias(result.clone());
    assert_eq!(wrapped.as_alias(), &result);

    assert_eq!(result.alias_target(), "alias_target.test");
}

#[test]
fn clone_alias_result() {
    let result = alias_result("domain5.test", "alias_target.test");

    let copy = result.clone_result(&NoIdna);
    assert_eq!(copy.domain_name(), "domain5.test");
    assert_eq!(copy.query_type().value(), DnsQueryType::Https.value());
    assert_eq!(copy.result_type(), ResultType::Alias);
    assert_eq!(copy.source(), Source::Dns);
    assert_eq!(copy.expiration(), Some(TimeTicks::default()));
    assert_eq!(copy.timed_expiration(), Some(Time::default()));
    assert_eq!(copy.as_alias().alias_target(), "alias_target.test");
}

#[test]
fn roundtrip_alias_result_through_serialization() {
    let result = alias_result_with_aaaa("domain6.test", "alias_target1.test");

    let value = result.to_value();
    let deserialized = HostResolverInternalResult::from_value(&value, &NoNames, &NoIdna)
        .expect("a serialized alias result is well-formed");
    assert_eq!(deserialized.result_type(), ResultType::Alias);

    let expected = HostResolverInternalAliasResult::new(
        &NoIdna,
        "domain6.test".to_string(),
        DnsQueryType::Aaaa,
        None,
        Time::default(),
        Source::Dns,
        "alias_target1.test".to_string(),
    );
    assert_eq!(deserialized.as_alias(), &expected);
}

#[test]
fn serialize_alias_result() {
    let value = alias_result_with_aaaa("domain6.test", "alias_target1.test").to_value();

    let expected = json(
        r#"
        {
          "alias_target": "alias_target1.test",
          "domain_name": "domain6.test",
          "query_type": "AAAA",
          "source": "dns",
          "timed_expiration": "0",
          "type": "alias"
        }
        "#,
    );
    assert_eq!(value, expected);
}

fn alias_result_with_aaaa(domain: &str, target: &str) -> HostResolverInternalAliasResult {
    HostResolverInternalAliasResult::new(
        &NoIdna,
        domain.to_string(),
        DnsQueryType::Aaaa,
        Some(TimeTicks::default()),
        Time::default(),
        Source::Dns,
        target.to_string(),
    )
}

#[test]
fn deserialize_malformed_alias_value() {
    let valid_value = alias_result_with_aaaa("domain6.test", "alias_target1.test").to_value();
    assert!(HostResolverInternalAliasResult::from_value(&valid_value, &NoIdna).is_some());

    let mut missing_domain = valid_value.clone();
    assert!(remove_key(&mut missing_domain, "domain_name"));
    assert!(HostResolverInternalAliasResult::from_value(&missing_domain, &NoIdna).is_none());

    let mut missing_qtype = valid_value.clone();
    assert!(remove_key(&mut missing_qtype, "query_type"));
    assert!(HostResolverInternalAliasResult::from_value(&missing_qtype, &NoIdna).is_none());
    let mut unknown_qtype = valid_value.clone();
    set_key(&mut unknown_qtype, "query_type", Value::from("foo"));
    assert!(HostResolverInternalAliasResult::from_value(&unknown_qtype, &NoIdna).is_none());

    let mut missing_value_type = valid_value.clone();
    assert!(remove_key(&mut missing_value_type, "type"));
    assert!(HostResolverInternalAliasResult::from_value(&missing_value_type, &NoIdna).is_none());
    let mut unknown_value_type = valid_value.clone();
    set_key(&mut unknown_value_type, "type", Value::from("foo"));
    assert!(HostResolverInternalAliasResult::from_value(&unknown_value_type, &NoIdna).is_none());

    let mut missing_source = valid_value.clone();
    assert!(remove_key(&mut missing_source, "source"));
    assert!(HostResolverInternalAliasResult::from_value(&missing_source, &NoIdna).is_none());
    let mut unknown_source = valid_value.clone();
    set_key(&mut unknown_source, "source", Value::from("foo"));
    assert!(HostResolverInternalAliasResult::from_value(&unknown_source, &NoIdna).is_none());

    let mut missing_expiration = valid_value.clone();
    assert!(remove_key(&mut missing_expiration, "timed_expiration"));
    assert!(HostResolverInternalAliasResult::from_value(&missing_expiration, &NoIdna).is_none());
    let mut invalid_expiration = valid_value.clone();
    set_key(
        &mut invalid_expiration,
        "timed_expiration",
        Value::from("foo"),
    );
    assert!(HostResolverInternalAliasResult::from_value(&invalid_expiration, &NoIdna).is_none());

    let mut missing_alias = valid_value.clone();
    assert!(remove_key(&mut missing_alias, "alias_target"));
    assert!(HostResolverInternalAliasResult::from_value(&missing_alias, &NoIdna).is_none());
    let mut invalid_alias = valid_value.clone();
    set_key(&mut invalid_alias, "alias_target", Value::Int(5));
    assert!(HostResolverInternalAliasResult::from_value(&invalid_alias, &NoIdna).is_none());
}
