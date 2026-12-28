// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/dns_attempt.h` and `net/dns/dns_attempt.cc`.
//!
//! A [`DnsAttempt`] is one asynchronous DNS exchange: it sends a query, waits
//! for a response, and returns the response that matches.

use std::rc::Rc;

use chromium_base::value::{Dict, Value};
use net_base_s2::net_errors::{
    Error, ERR_DNS_FORMAT_ERROR, ERR_DNS_NOT_IMPLEMENTED, ERR_DNS_OTHER_FAILURE, ERR_DNS_REFUSED,
    ERR_DNS_SERVER_FAILURE, ERR_NAME_NOT_RESOLVED,
};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_cert_s2::dns_protocol::{
    RCODE_FORMERR, RCODE_NOERROR, RCODE_NOTIMP, RCODE_NXDOMAIN, RCODE_REFUSED, RCODE_SERVFAIL,
};
use net_dns_s3::dns_response::DnsResponse;
use net_dns_s4::dns_query::DnsQuery;
use net_log_s1::net_log_capture_mode::NetLogCaptureMode;
use net_log_s1::net_log_source::NetLogSource;
use net_log_s1::net_log_values::net_log_binary_value;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use net_ssl_s1::resolution_details::DohResolutionDetails;

/// `DnsAttempt::kTrafficAnnotation`.
///
/// The `proto` text of the C++ annotation is passed to the macro as a plain
/// string. The Rust macro does not use it.
pub const TRAFFIC_ANNOTATION_PROTO: &str = r#"
      semantics {
        sender: "DNS Transaction"
        description:
          "DNS Transaction implements a stub DNS resolver as defined in RFC "
          "1034."
        trigger:
          "Any network request that may require DNS resolution, including "
          "navigations, connecting to a proxy server, detecting proxy "
          "settings, getting proxy config, certificate checking, and more."
        data:
          "Domain name that needs resolution."
        destination: OTHER
        destination_other:
          "The connection is made to a DNS server based on user's network "
          "settings."
        last_reviewed: "2026-02-17"
        internal {
          contacts {
            owners: "//net/dns/OWNERS"
          }
          contacts {
            owners: "//net/OWNERS"
          }
        }
        user_data {
          type: SENSITIVE_URL
        }
      }
      policy {
        cookies_allowed: NO
        setting:
          "This feature cannot be disabled. Without DNS Transactions Chrome "
          "cannot resolve host names."
        policy_exception_justification:
          "Essential for Chrome's navigation."
      }"#;

/// `DnsAttempt::kTrafficAnnotation`.
pub fn traffic_annotation() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(
        StringLiteralToHash::new("dns_transaction"),
        TRAFFIC_ANNOTATION_PROTO,
    )
}

/// `DnsAttempt::FailureRcodeToNetError`. The caller passes a response code
/// other than `NOERROR`, as the C++ `DCHECK_NE` requires.
///
/// Panics if `rcode` is `NOERROR`, as the C++ `DCHECK_NE` does in debug builds.
/// The C++ maps it to `ERR_DNS_OTHER_FAILURE` in release builds, and this port
/// does the same.
pub fn failure_rcode_to_net_error(rcode: i32) -> Error {
    debug_assert_ne!(i32::from(RCODE_NOERROR), rcode);
    match rcode {
        r if r == i32::from(RCODE_FORMERR) => ERR_DNS_FORMAT_ERROR,
        r if r == i32::from(RCODE_SERVFAIL) => ERR_DNS_SERVER_FAILURE,
        r if r == i32::from(RCODE_NXDOMAIN) => ERR_NAME_NOT_RESOLVED,
        r if r == i32::from(RCODE_NOTIMP) => ERR_DNS_NOT_IMPLEMENTED,
        r if r == i32::from(RCODE_REFUSED) => ERR_DNS_REFUSED,
        _ => ERR_DNS_OTHER_FAILURE,
    }
}

/// `DnsAttempt::NetLogStartParams`: the `hostname` and `query_type` of a query.
pub fn net_log_start_params(hostname: &str, qtype: u16) -> Dict {
    let mut dict = Dict::new();
    dict.insert("hostname".to_owned(), Value::String(hostname.to_owned()));
    dict.insert("query_type".to_owned(), Value::Int(i32::from(qtype)));
    dict
}

/// One asynchronous DNS exchange. This is the abstract `DnsAttempt` class.
pub trait DnsAttempt {
    /// The index of the destination server within `DnsConfig::nameservers`
    /// (or `DnsConfig::dns_over_https_servers` for secure transactions). This
    /// is the `server_index_` that the C++ base class stores.
    fn server_index(&self) -> usize;

    /// Starts the attempt. Returns `ERR_IO_PENDING` if it cannot complete
    /// synchronously, and calls `callback` upon completion.
    fn start(&mut self, callback: CompletionOnceCallback) -> i32;

    /// Returns the query of this attempt, or `None` if there is none. In C++
    /// this is used only to create new attempts.
    fn get_query(&self) -> Option<Rc<DnsQuery>>;

    /// Returns the response, or `None` if no matching response has been
    /// received from the server.
    fn get_response(&self) -> Option<Rc<DnsResponse>>;

    /// Returns the bytes of the response, for the NetLog.
    fn get_raw_response_buffer_for_log(&self) -> Value;

    /// Returns DoH resolution details if this attempt performed DoH resolution
    /// successfully. The C++ base class returns `std::nullopt`.
    fn get_doh_resolution_details(&self) -> Option<DohResolutionDetails> {
        None
    }

    /// Returns the source of the NetLog of the socket. The C++ `GetSocketNetLog`
    /// returns the whole `NetLogWithSource`. Every caller in this crate reads
    /// only its source, and a trait method cannot return a borrow of a socket
    /// that is held in a `RefCell`, so this returns the source.
    fn get_socket_net_log_source(&self) -> NetLogSource;

    /// True if the attempt is pending, that is, waiting for a server response.
    fn is_pending(&self) -> bool;

    /// `DnsAttempt::NetLogResponseParams`: a dict with the received response,
    /// and the source of the socket. The request must have completed before
    /// this is called.
    fn net_log_response_params(&self, capture_mode: NetLogCaptureMode) -> Dict {
        let mut dict = Dict::new();
        if let Some(response) = self.get_response() {
            debug_assert!(response.is_valid());
            dict.insert("rcode".to_owned(), Value::Int(i32::from(response.rcode())));
            dict.insert(
                "answer_count".to_owned(),
                Value::Int(clamp_to_i32(response.answer_count())),
            );
            dict.insert(
                "additional_answer_count".to_owned(),
                Value::Int(clamp_to_i32(response.additional_answer_count())),
            );
        }
        self.get_socket_net_log_source()
            .add_to_event_parameters(&mut dict);
        if capture_mode == NetLogCaptureMode::Everything {
            dict.insert(
                "response_buffer".to_owned(),
                self.get_raw_response_buffer_for_log(),
            );
        }
        dict
    }
}

/// `static_cast<int>` of a count. The counts are `uint32_t` in C++, and a count
/// above `i32::MAX` gives `i32::MAX` here instead of a negative number.
fn clamp_to_i32(count: u32) -> i32 {
    i32::try_from(count).unwrap_or(i32::MAX)
}

/// The NetLog bytes of a response buffer, as `NetLogBinaryValue` gives them.
/// `size` is the `io_buffer_size()` of the response.
pub fn response_buffer_for_log(response: Option<&DnsResponse>) -> Value {
    match response {
        None => Value::Null,
        Some(response) => match response.io_buffer() {
            None => Value::Null,
            Some(buffer) => {
                let size = response.io_buffer_size().min(buffer.span().len());
                net_log_binary_value(buffer.first(size))
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failure_rcode_maps_each_code() {
        assert_eq!(failure_rcode_to_net_error(1), ERR_DNS_FORMAT_ERROR);
        assert_eq!(failure_rcode_to_net_error(2), ERR_DNS_SERVER_FAILURE);
        assert_eq!(failure_rcode_to_net_error(3), ERR_NAME_NOT_RESOLVED);
        assert_eq!(failure_rcode_to_net_error(4), ERR_DNS_NOT_IMPLEMENTED);
        assert_eq!(failure_rcode_to_net_error(5), ERR_DNS_REFUSED);
        assert_eq!(failure_rcode_to_net_error(6), ERR_DNS_OTHER_FAILURE);
        assert_eq!(failure_rcode_to_net_error(15), ERR_DNS_OTHER_FAILURE);
    }

    #[test]
    fn net_log_start_params_has_hostname_and_type() {
        let dict = net_log_start_params("example.com", 28);
        assert_eq!(
            dict.get("hostname"),
            Some(&Value::String("example.com".to_owned()))
        );
        assert_eq!(dict.get("query_type"), Some(&Value::Int(28)));
        assert_eq!(dict.len(), 2);
    }

    #[test]
    fn clamp_to_i32_saturates() {
        assert_eq!(clamp_to_i32(7), 7);
        assert_eq!(clamp_to_i32(u32::MAX), i32::MAX);
    }
}
