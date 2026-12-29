// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/reporting_api_endpoint_mojom_traits.h`
//! and `.cc`: the `StructTraits` of `net::ReportingEndpoint`.
//!
//! The origin and the network anonymization key are read and written by the
//! traits of other slices, which are not in any crate. The caller gives those
//! conversions as closures. The URL conversion is the one of the URL traits:
//! a URL that is too long, or not valid, is refused when read.

use chromium_base::token::UnguessableToken;
use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken as wire_token;
use chromium_mojom::services::network::public::mojom::network_anonymization_key as wire_nak;
use chromium_mojom::services::network::public::mojom::reporting_service as wire;
use chromium_mojom::url::mojom::origin::Origin as wire_origin;
use chromium_mojom::url::mojom::url::Url as wire_url;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_reporting_s1::reporting_endpoint::{
    EndpointInfo, ReportingEndpoint, ReportingEndpointGroupKey, Statistics,
};
use url_parse_s1::gurl;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `url::kMaxURLChars`.
const K_MAX_URL_CHARS: usize = 2 * 1024 * 1024;

/// The `url` getter: the spec of the URL, or the empty string if the URL is not
/// valid or too long, as the URL traits of `GURL` write it.
pub fn url_to_mojom(url: &GURL) -> wire_url {
    let spec = url.possibly_invalid_spec();
    let text = if spec.len() > K_MAX_URL_CHARS || !url.is_valid() {
        String::new()
    } else {
        String::from_utf8_lossy(spec).into_owned()
    };
    wire_url { url: text }
}

/// Reads a URL as the URL traits of `GURL` do: a URL that is too long, or
/// non-empty and not valid, is refused.
pub fn url_from_mojom(url: &str) -> Option<GURL> {
    if url.len() > K_MAX_URL_CHARS {
        return None;
    }
    let parsed = gurl(url);
    if !url.is_empty()
        && (!parsed.is_valid() || parsed.possibly_invalid_spec().len() > K_MAX_URL_CHARS)
    {
        return None;
    }
    Some(parsed)
}

/// The `StructTraits<ReportingApiEndpointDataView, net::ReportingEndpoint>`
/// getters, as a wire struct. `origin_to_mojom` gives the origin of the group
/// key, and `None` means there is none, which fails the write since the wire
/// struct has no null origin. `nak_to_mojom` gives the network anonymization key.
pub fn reporting_endpoint_to_mojom(
    endpoint: &ReportingEndpoint,
    origin_to_mojom: impl FnOnce(&Origin) -> Option<wire_origin>,
    nak_to_mojom: impl FnOnce(&NetworkAnonymizationKey) -> Option<wire_nak::NetworkAnonymizationKey>,
) -> Option<wire::ReportingApiEndpoint> {
    let origin = origin_to_mojom(endpoint.group_key.origin.as_ref()?)?;
    let nak = nak_to_mojom(&endpoint.group_key.network_anonymization_key)?;
    Some(wire::ReportingApiEndpoint {
        url: url_to_mojom(&endpoint.info.url),
        attempted_uploads: endpoint.stats.attempted_uploads,
        successful_uploads: endpoint.stats.successful_uploads,
        attempted_reports: endpoint.stats.attempted_reports,
        successful_reports: endpoint.stats.successful_reports,
        priority: endpoint.info.priority,
        weight: endpoint.info.weight,
        origin,
        group_name: endpoint.group_key.group_name.clone(),
        network_anonymization_key: nak,
        reporting_source: endpoint.group_key.reporting_source.map(|token| {
            let token = token.token();
            wire_token {
                high: token.high,
                low: token.low,
            }
        }),
    })
}

/// `StructTraits<ReportingApiEndpointDataView, net::ReportingEndpoint>::Read`.
///
/// Each read is in the order of the C++: the URL, the origin, the group name,
/// the network anonymization key and the reporting source. A failed read fails
/// the whole, and `out` is not changed. The numbers are then copied.
pub fn reporting_endpoint_from_mojom(
    data: wire::ReportingApiEndpoint,
    origin_from_mojom: impl FnOnce(wire_origin) -> Option<Origin>,
    nak_from_mojom: impl FnOnce(wire_nak::NetworkAnonymizationKey) -> Option<NetworkAnonymizationKey>,
) -> Option<ReportingEndpoint> {
    let url = url_from_mojom(&data.url.url)?;
    let origin = origin_from_mojom(data.origin)?;
    let network_anonymization_key = nak_from_mojom(data.network_anonymization_key)?;
    let reporting_source = match data.reporting_source {
        None => None,
        Some(token) => Some(UnguessableToken::deserialize(token.high, token.low)?),
    };
    Some(ReportingEndpoint {
        group_key: ReportingEndpointGroupKey {
            reporting_source,
            network_anonymization_key,
            origin: Some(origin),
            group_name: data.group_name,
            ..Default::default()
        },
        info: EndpointInfo {
            url,
            priority: data.priority,
            weight: data.weight,
        },
        stats: Statistics {
            attempted_uploads: data.attempted_uploads,
            successful_uploads: data.successful_uploads,
            attempted_reports: data.attempted_reports,
            successful_reports: data.successful_reports,
        },
    })
}
