// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the response helpers of `services/network/mdns_responder.cc`: the
//! `network::mdns_helper` functions, and the record builders that they use.

use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::time::TimeDelta;
use net_base_s1::ip_address::IPAddress;
use net_base_s2::address_family::AddressFamily;
use net_base_s4::io_buffer::IOBufferWithSize;
use net_cert_s2::dns_protocol;
use net_dns_s2::dns_util::create_name_pointer;
use net_dns_s3::dns_response::{DnsResourceRecord, DnsResponse};
use net_dns_s4::dns_query::DnsQuery;

/// `kDefaultTtlForRecordWithHostname`: RFC 6762, Section 10.
pub(crate) const DEFAULT_TTL_FOR_RECORD_WITH_HOSTNAME: TimeDelta = TimeDelta::from_secs(120);

/// `sizeof(dns_protocol::Header)`: six 16-bit fields.
const DNS_HEADER_SIZE: u16 = 12;

/// The TTL in seconds as the 32-bit field of a record. C++ `checked_cast`
/// stops the process when it does not fit, which this port does as well.
fn ttl_seconds(ttl: TimeDelta) -> u32 {
    let seconds = ttl.in_secs();
    assert!(
        u32::try_from(seconds).is_ok(),
        "TTL does not fit in 32 bits"
    );
    seconds as u32
}

/// `QueryTypeAndAddressFamilyAreCompatible`.
pub(crate) fn query_type_and_address_family_are_compatible(qtype: u16, af: AddressFamily) -> bool {
    match qtype {
        dns_protocol::TYPE_A => af == AddressFamily::Ipv4,
        dns_protocol::TYPE_AAAA => af == AddressFamily::Ipv6,
        dns_protocol::TYPE_ANY => af == AddressFamily::Ipv4 || af == AddressFamily::Ipv6,
        _ => false,
    }
}

/// `CreateAddressResourceRecords`: one A or AAAA record per name. The records
/// own their RDATA, so they outlive the map.
fn create_address_resource_records(
    name_addr_map: &BTreeMap<String, IPAddress>,
    ttl: TimeDelta,
) -> Vec<DnsResourceRecord<'static>> {
    let mut address_records = Vec::new();
    for (name, ip) in name_addr_map {
        debug_assert!(ip.is_ipv4() || ip.is_ipv6());
        let mut record = DnsResourceRecord::default();
        record.name = name.as_bytes().to_vec();
        record.r#type = if ip.is_ipv4() {
            dns_protocol::TYPE_A
        } else {
            dns_protocol::TYPE_AAAA
        };
        // Set the cache-flush bit to assert that this information is the truth and
        // the whole truth.
        record.klass = dns_protocol::CLASS_IN | dns_protocol::FLAG_CACHE_FLUSH;
        record.ttl = ttl_seconds(ttl);
        record.set_owned_rdata(ip.bytes().span());
        address_records.push(record);
    }
    address_records
}

/// `CreateNsecRdata`: the NSEC RDATA that asserts that only the address record
/// of `addr` exists. The Next Domain Name is a pointer to the NSEC record that
/// contains the RDATA, at `containing_nsec_rr_offset`.
fn create_nsec_rdata(addr: &IPAddress, containing_nsec_rr_offset: u16) -> Vec<u8> {
    debug_assert!(addr.is_ipv4() || addr.is_ipv6());
    // Each NSEC rdata is 5 octets for type A, and 8 octets for type AAAA:
    //
    // 2 octets for Next Domain Name as a pointer to the name field
    // (DnsResourceRecord::name) of the NSEC record that will contain this RDATA;
    // 1 octet for Window Block, which is always 0;
    // 1 octet for Bitmap Length with value X, where X=1 for type A and X=4 for
    // type AAAA;
    // X octet(s) for Bitmap, 0x40 for type A and 0x00000008 for type AAAA.
    let mut rdata = Vec::new();
    rdata.extend_from_slice(&create_name_pointer(containing_nsec_rr_offset));
    if addr.is_ipv4() {
        rdata.extend_from_slice(&[0x00, 0x01, 0x40]);
    } else {
        rdata.extend_from_slice(&[0x00, 0x04, 0x00, 0x00, 0x00, 0x08]);
    }
    rdata
}

/// `CreateNsecResourceRecords`: one NSEC record per name. `first_nsec_rr_offset`
/// is the offset of the first of them in the message. The offsets are 16 bits,
/// and they wrap as the C++ `uint16_t` does.
fn create_nsec_resource_records(
    name_addr_map: &BTreeMap<String, IPAddress>,
    first_nsec_rr_offset: u16,
) -> Vec<DnsResourceRecord<'static>> {
    let mut nsec_records = Vec::new();
    let mut cur_rr_offset = first_nsec_rr_offset;
    for (name, addr) in name_addr_map {
        let mut record = DnsResourceRecord::default();
        record.name = name.as_bytes().to_vec();
        record.r#type = dns_protocol::TYPE_NSEC;
        record.klass = dns_protocol::CLASS_IN | dns_protocol::FLAG_CACHE_FLUSH;
        // RFC 6762, Section 6.1. TTL should be the same as that of what the record
        // would have.
        record.ttl = ttl_seconds(DEFAULT_TTL_FOR_RECORD_WITH_HOSTNAME);
        let rdata = create_nsec_rdata(addr, cur_rr_offset);
        record.set_owned_rdata(&rdata);
        let size = record.calculate_record_size();
        cur_rr_offset = cur_rr_offset.wrapping_add(size as u16);
        nsec_records.push(record);
    }
    nsec_records
}

/// `IsProbeQuery`. A probe is detected by the qtype ANY alone, which is the
/// only check the C++ makes.
pub(crate) fn is_probe_query(query: &DnsQuery) -> bool {
    query.qtype() == Some(dns_protocol::TYPE_ANY)
}

/// Copies a built response into a buffer of its own size, as C++ does with
/// `response.io_buffer()->first(size)`.
fn response_to_buffer(response: &DnsResponse) -> Rc<IOBufferWithSize> {
    let size = response.io_buffer_size();
    let mut buf = IOBufferWithSize::new(size);
    debug_assert!(response.io_buffer().is_some());
    if let Some(source) = response.io_buffer() {
        if let (Some(dst), Some(src)) = (buf.span_mut().get_mut(..size), source.span().get(..size))
        {
            dst.copy_from_slice(src);
        }
    }
    Rc::new(buf)
}

/// `network::mdns_helper::CreateResolutionResponse`. The Answer section has the
/// address records of `name_addr_map`. With a nonzero `ttl`, the Additional
/// section has the NSEC records that assert that only those records exist.
///
/// # Panics
///
/// If `name_addr_map` is empty, or if `ttl` does not fit in 32 bits seconds.
pub fn create_resolution_response(
    ttl: TimeDelta,
    name_addr_map: &BTreeMap<String, IPAddress>,
) -> Rc<IOBufferWithSize> {
    debug_assert!(!name_addr_map.is_empty());
    let answers = create_address_resource_records(name_addr_map, ttl);
    let mut additional_records = Vec::new();
    if ttl != TimeDelta::ZERO {
        // C++ `uint16_t cur_size = std::accumulate(..., sizeof(Header), ...)`.
        let mut cur_size: u16 = DNS_HEADER_SIZE;
        for answer in &answers {
            cur_size = cur_size.wrapping_add(answer.calculate_record_size() as u16);
        }
        additional_records = create_nsec_resource_records(name_addr_map, cur_size);
    }
    // RFC 6762, Section 6: mDNS responses MUST NOT contain any questions.
    // Section 18.1: in mDNS responses, ID MUST be set to zero.
    let response = DnsResponse::new_response(0, true, &answers, &[], &additional_records, None);
    response_to_buffer(&response)
}

/// `network::mdns_helper::CreateNegativeResponse`. The Answer section has the
/// NSEC records of `name_addr_map`, and the Additional section has the address
/// records.
///
/// # Panics
///
/// If `name_addr_map` is empty.
pub fn create_negative_response(
    name_addr_map: &BTreeMap<String, IPAddress>,
) -> Rc<IOBufferWithSize> {
    debug_assert!(!name_addr_map.is_empty());
    let nsec_records = create_nsec_resource_records(name_addr_map, DNS_HEADER_SIZE);
    let additional_records =
        create_address_resource_records(name_addr_map, DEFAULT_TTL_FOR_RECORD_WITH_HOSTNAME);
    let response =
        DnsResponse::new_response(0, true, &nsec_records, &[], &additional_records, None);
    response_to_buffer(&response)
}
