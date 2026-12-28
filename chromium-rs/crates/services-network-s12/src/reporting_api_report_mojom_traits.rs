// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/reporting_api_report_mojom_traits.h`
//! and `.cc`: conversions of `net::ReportingReport` to and from the
//! `network.mojom.ReportingApiReport` message.
//!
//! The C++ `StructTraits` getters become [`report_to_mojom`]. The C++ `Read`
//! becomes [`report_from_mojom`], which returns `false` where the C++ returns
//! `false`.

use chromium_base::token::UnguessableToken;
use chromium_base::value::Dict;
use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken as wire_token;
use chromium_mojom::services::network::public::mojom::reporting_service as wire;
use chromium_mojom::url::mojom::url::Url as wire_url;
use net_reporting_s1::reporting_report::{ReportingReport, ReportingReportStatus};
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

/// `url::kMaxURLChars`.
const K_MAX_URL_CHARS: usize = 2 * 1024 * 1024;

/// `EnumTraits<ReportingApiReportStatus, net::ReportingReport::Status>::ToMojom`.
pub fn status_to_mojom(status: ReportingReportStatus) -> wire::ReportingApiReportStatus {
    match status {
        ReportingReportStatus::Queued => wire::ReportingApiReportStatus::kQueued,
        ReportingReportStatus::Pending => wire::ReportingApiReportStatus::kPending,
        ReportingReportStatus::Doomed => wire::ReportingApiReportStatus::kDoomed,
        ReportingReportStatus::Success => wire::ReportingApiReportStatus::kSuccess,
    }
}

/// `EnumTraits<ReportingApiReportStatus, net::ReportingReport::Status>::FromMojom`.
pub fn status_from_mojom(input: wire::ReportingApiReportStatus) -> ReportingReportStatus {
    match input {
        wire::ReportingApiReportStatus::kQueued => ReportingReportStatus::Queued,
        wire::ReportingApiReportStatus::kPending => ReportingReportStatus::Pending,
        wire::ReportingApiReportStatus::kDoomed => ReportingReportStatus::Doomed,
        wire::ReportingApiReportStatus::kSuccess => ReportingReportStatus::Success,
    }
}

/// The URL is sent as an empty string when it is not valid or too long, as the
/// C++ `url` getter of `StructTraits<url::mojom::UrlDataView, GURL>` does.
pub(crate) fn url_to_mojom(url: &GURL) -> wire_url {
    let spec = url.possibly_invalid_spec();
    let text = if spec.len() > K_MAX_URL_CHARS || !url.is_valid() {
        String::new()
    } else {
        String::from_utf8_lossy(spec).into_owned()
    };
    wire_url { url: text }
}

/// Reads a URL the way the C++ `Read` of `StructTraits<url::mojom::UrlDataView,
/// GURL>` does: too long is a failure, and a non-empty URL that is not valid
/// is a failure.
fn url_from_mojom(url: &str) -> Option<GURL> {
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

/// The `StructTraits<ReportingApiReportDataView, net::ReportingReport>` getters.
pub fn report_to_mojom(report: &ReportingReport) -> wire::ReportingApiReport {
    let token = report.id.token();
    wire::ReportingApiReport {
        id: wire_token {
            high: token.high,
            low: token.low,
        },
        url: url_to_mojom(&report.url),
        group: report.group.clone(),
        r#type: report.report_type.clone(),
        timestamp: report.queued,
        depth: report.depth,
        attempts: report.attempts,
        body: report.body.clone(),
        status: status_to_mojom(report.status),
    }
}

/// The C++ `StructTraits<ReportingApiReportDataView, net::ReportingReport>::Read`.
///
/// Fills in `id`, `url`, `group`, `type`, `queued`, `depth`, `attempts`,
/// `status` and `body` of `out`, and leaves its other fields as they are. The
/// C++ writes each field as it reads it, so a failed read leaves the earlier
/// fields changed. Here `out` is changed only when the whole read succeeds.
///
/// Returns `false` when the id is zero, the URL is invalid or too long.
pub fn report_from_mojom(data: wire::ReportingApiReport, out: &mut ReportingReport) -> bool {
    let Some(id) = UnguessableToken::deserialize(data.id.high, data.id.low) else {
        return false;
    };
    let Some(url) = url_from_mojom(&data.url.url) else {
        return false;
    };
    let body: Dict = data.body;
    out.id = id;
    out.url = url;
    out.group = data.group;
    out.report_type = data.r#type;
    out.queued = data.timestamp;
    out.depth = data.depth;
    out.attempts = data.attempts;
    out.status = status_from_mojom(data.status);
    out.body = body;
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeTicks;

    fn sample_report() -> ReportingReport {
        ReportingReport::new(
            None,
            net_base_s4::network_anonymization_key::NetworkAnonymizationKey::default(),
            &gurl("https://example.test/report"),
            "agent",
            "group",
            "network-error",
            Dict::new(),
            2,
            TimeTicks::default(),
            net_reporting_s1::reporting_target_type::ReportingTargetType::Developer,
        )
    }

    fn wire_report(url: &str, id: wire_token) -> wire::ReportingApiReport {
        wire::ReportingApiReport {
            id,
            url: wire_url {
                url: url.to_string(),
            },
            group: "group".to_string(),
            r#type: "type".to_string(),
            timestamp: TimeTicks::default(),
            depth: 1,
            attempts: 3,
            body: Dict::new(),
            status: wire::ReportingApiReportStatus::kPending,
        }
    }

    #[test]
    fn status_round_trips() {
        for status in [
            ReportingReportStatus::Queued,
            ReportingReportStatus::Pending,
            ReportingReportStatus::Doomed,
            ReportingReportStatus::Success,
        ] {
            assert_eq!(status_from_mojom(status_to_mojom(status)), status);
        }
    }

    #[test]
    fn report_to_mojom_copies_fields() {
        let report = sample_report();
        let wire = report_to_mojom(&report);
        assert_eq!(wire.url.url, "https://example.test/report");
        assert_eq!(wire.group, "group");
        assert_eq!(wire.r#type, "network-error");
        assert_eq!(wire.depth, 2);
        assert_eq!(wire.attempts, 0);
        assert_eq!(wire.status, wire::ReportingApiReportStatus::kQueued);
        assert_eq!(wire.id.high, report.id.token().high);
        assert_eq!(wire.id.low, report.id.token().low);
    }

    #[test]
    fn report_to_mojom_sends_invalid_url_as_empty() {
        let mut report = sample_report();
        report.url = gurl("not a url");
        assert_eq!(report_to_mojom(&report).url.url, "");
    }

    #[test]
    fn read_sets_fields() {
        let mut out = sample_report();
        let id = wire_token { high: 1, low: 2 };
        assert!(report_from_mojom(
            wire_report("https://b.test/", id),
            &mut out
        ));
        assert_eq!(out.url.possibly_invalid_spec(), b"https://b.test/");
        assert_eq!(out.group, "group");
        assert_eq!(out.report_type, "type");
        assert_eq!(out.depth, 1);
        assert_eq!(out.attempts, 3);
        assert_eq!(out.status, ReportingReportStatus::Pending);
        assert_eq!(out.id.token().high, 1);
        assert_eq!(out.id.token().low, 2);
        // The fields that the message does not carry keep their values.
        assert_eq!(out.user_agent, "agent");
    }

    #[test]
    fn read_refuses_zero_id() {
        let mut out = sample_report();
        let before = out.clone();
        let id = wire_token { high: 0, low: 0 };
        assert!(!report_from_mojom(
            wire_report("https://b.test/", id),
            &mut out
        ));
        assert_eq!(
            out.url.possibly_invalid_spec(),
            before.url.possibly_invalid_spec()
        );
        assert_eq!(out.id.token(), before.id.token());
    }

    #[test]
    fn read_refuses_invalid_url() {
        let mut out = sample_report();
        let id = wire_token { high: 1, low: 2 };
        assert!(!report_from_mojom(wire_report("not a url", id), &mut out));
        assert_eq!(out.group, "group");
    }

    #[test]
    fn read_accepts_empty_url() {
        let mut out = sample_report();
        let id = wire_token { high: 1, low: 2 };
        assert!(report_from_mojom(wire_report("", id), &mut out));
        assert_eq!(out.url.possibly_invalid_spec(), b"");
    }

    #[test]
    fn read_refuses_too_long_url() {
        let mut out = sample_report();
        let id = wire_token { high: 1, low: 2 };
        let long = "a".repeat(K_MAX_URL_CHARS + 1);
        assert!(!report_from_mojom(wire_report(&long, id), &mut out));
    }
}
