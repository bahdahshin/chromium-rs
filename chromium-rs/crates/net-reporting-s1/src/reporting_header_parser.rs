// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/reporting/reporting_header_parser.h`.
//!
//! The parser's code is in `reporting_header_parser.cc`, which is not in this
//! crate. The class is therefore an interface: [`ReportingHeaderParser`] is
//! implemented by that code. C++ static member functions become associated
//! functions of the trait.

use std::collections::BTreeMap;

use chromium_base::token::UnguessableToken;
use chromium_base::value::Value;
use net_base_s4::isolation_info::IsolationInfo;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use url_s3::origin::Origin;

use crate::reporting_context::ReportingContext;

/// Parses Report-To and Reporting-Endpoints headers and passes the results to
/// the cache of a [`ReportingContext`].
pub trait ReportingHeaderParser {
    /// Tries to parse a Reporting-Endpoints header. Returns an empty map if
    /// parsing failed and the header should be ignored. Otherwise returns a
    /// (possibly empty) mapping of endpoint names to URLs.
    ///
    /// The header is text. The caller converts the raw header bytes first.
    fn parse_reporting_endpoints(header: &str) -> BTreeMap<String, String>;

    /// Parses a Report-To header value that was already read as JSON. `list` is
    /// the outer list of the header.
    fn parse_report_to_header<C: ReportingContext>(
        context: &mut C,
        network_anonymization_key: &NetworkAnonymizationKey,
        origin: &Origin,
        list: &[Value],
    );

    /// Stores the endpoints of a Reporting-Endpoints header for the document or
    /// worker `reporting_source`.
    ///
    /// `isolation_info` is stored in the cache with the source, and is used for
    /// the credentials of the reports. `network_anonymization_key` is the NAK
    /// that is passed in with reports to be queued. It must match the NAK of
    /// `isolation_info`, unless it is empty.
    #[allow(clippy::too_many_arguments)]
    fn process_parsed_reporting_endpoints_header<C: ReportingContext>(
        context: &mut C,
        reporting_source: &UnguessableToken,
        isolation_info: &IsolationInfo,
        network_anonymization_key: &NetworkAnonymizationKey,
        origin: &Origin,
        parsed_header: BTreeMap<String, String>,
    );
}
