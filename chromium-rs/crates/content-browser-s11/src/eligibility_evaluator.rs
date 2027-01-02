// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/services/resource_broker/eligibility_evaluator.h` and
//! `.cc`.

use chromium_base::time::{Time, TimeDelta};
use chromium_mojom::services::network::public::mojom::fetch_api::FetchResponseType;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;

/// `content::EligibilityFailureReason`: bit flags of the reasons why a response
/// is ineligible for cross-renderer deduplication. Several may be set.
///
/// The C++ enum is unscoped, so each value is a `u32` constant here.
pub struct EligibilityFailureReason;

impl EligibilityFailureReason {
    /// `kEligible`: no reason.
    pub const ELIGIBLE: u32 = 0;
    /// `kInvalidResponseType`: an error or opaque-redirect response with no
    /// resource body. Plain opaque (`no-cors`) responses are eligible.
    pub const INVALID_RESPONSE_TYPE: u32 = 1 << 0;
    /// `kNotCacheableStable`: a non-200 status, missing headers, zero
    /// freshness, a disallowed `Vary`, or HTTP authentication.
    pub const NOT_CACHEABLE_STABLE: u32 = 1 << 1;
    /// `kBelowMinSize`: the body is smaller than [`MIN_ELIGIBLE_BODY_SIZE`].
    pub const BELOW_MIN_SIZE: u32 = 1 << 2;
    /// `kPartialContent`: a range request or a 206 Partial Content response.
    pub const PARTIAL_CONTENT: u32 = 1 << 3;
}

/// `kMinEligibleBodySize`: the minimum body size worth deduplicating (16 KiB).
pub const MIN_ELIGIBLE_BODY_SIZE: u64 = 16 * 1024;

/// The services that the evaluation needs from the process: the current time,
/// which `base::Time::Now()` gives in C++, and the header parsing
/// dependencies.
pub trait EligibilityDeps: ResponseHeadersDeps {
    /// `base::Time::Now()`.
    fn now(&self) -> Time;
}

/// `allowed` in `HasDisallowedVary()`. Compared without case.
const ALLOWED_VARY_FIELDS: [&[u8]; 6] = [
    b"Accept-Encoding",
    b"Accept",
    b"Origin",
    b"Sec-Fetch-Dest",
    b"Sec-Fetch-Mode",
    b"Sec-Fetch-Site",
];

/// Allows standard `Vary` headers commonly sent by CDNs on static assets for
/// content negotiation and Fetch Metadata or CORS. Any other field is
/// disallowed. Empty fields are skipped.
fn has_disallowed_vary(headers: &HttpResponseHeaders) -> bool {
    let mut iter = 0_usize;
    while let Some(field) = headers.enumerate_header(Some(&mut iter), b"Vary") {
        if field.is_empty() {
            continue;
        }
        let allowed = ALLOWED_VARY_FIELDS
            .iter()
            .any(|name| field.eq_ignore_ascii_case(name));
        if !allowed {
            return true;
        }
    }
    false
}

fn is_cacheable_stable(
    deps: &dyn EligibilityDeps,
    head: &URLResponseHead,
    request_has_authorization_header: bool,
) -> bool {
    if request_has_authorization_header || head.did_use_server_http_auth {
        return false;
    }
    let Some(headers) = head.headers.as_ref() else {
        return false;
    };
    let headers = HttpResponseHeaders::new(deps, &headers.headers);
    if headers.response_code() != HttpStatusCode::HTTP_OK.0 {
        return false;
    }
    // A null `response_time` is replaced by the current time, as in C++.
    let response_time = if head.response_time.is_null() {
        deps.now()
    } else {
        head.response_time
    };
    if headers
        .get_freshness_lifetimes(deps, response_time)
        .freshness
        == TimeDelta::default()
    {
        return false;
    }
    if has_disallowed_vary(&headers) {
        return false;
    }
    if headers.has_header(b"WWW-Authenticate") || headers.has_header(b"Proxy-Authenticate") {
        return false;
    }
    true
}

/// `EvaluateHeadEligibility()`: the checks that depend only on the request and
/// the response head, before the body is read.
pub fn evaluate_head_eligibility(
    deps: &dyn EligibilityDeps,
    head: &URLResponseHead,
    request_has_authorization_header: bool,
) -> u32 {
    let mut failures = EligibilityFailureReason::ELIGIBLE;
    if head.response_type == FetchResponseType::kOpaqueRedirect
        || head.response_type == FetchResponseType::kError
    {
        failures |= EligibilityFailureReason::INVALID_RESPONSE_TYPE;
    }
    let is_partial_content = head.headers.as_ref().is_some_and(|headers| {
        HttpResponseHeaders::new(deps, &headers.headers).response_code()
            == HttpStatusCode::HTTP_PARTIAL_CONTENT.0
    });
    if head.has_range_requested || is_partial_content {
        failures |= EligibilityFailureReason::PARTIAL_CONTENT;
    }
    if !is_cacheable_stable(deps, head, request_has_authorization_header) {
        failures |= EligibilityFailureReason::NOT_CACHEABLE_STABLE;
    }
    failures
}

/// `EvaluateBodyEligibility()`: the checks that depend on the completed body
/// size.
pub fn evaluate_body_eligibility(body_size: u64) -> u32 {
    if body_size < MIN_ELIGIBLE_BODY_SIZE {
        EligibilityFailureReason::BELOW_MIN_SIZE
    } else {
        EligibilityFailureReason::ELIGIBLE
    }
}

/// `EvaluateEligibility()`: the head and body checks together.
pub fn evaluate_eligibility(
    deps: &dyn EligibilityDeps,
    head: &URLResponseHead,
    request_has_authorization_header: bool,
    body_size: u64,
) -> u32 {
    evaluate_head_eligibility(deps, head, request_has_authorization_header)
        | evaluate_body_eligibility(body_size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders as MojomHeaders;
    use http_util::assemble_raw_headers;

    /// Parses `Sun, 06 Nov 1994 08:49:37 GMT`, the form that the tests use. The
    /// fake does not read other forms. Same result as `FromUTCString` for them.
    fn parse_http_date(text: &[u8]) -> Option<Time> {
        let text = std::str::from_utf8(text).ok()?;
        let parts: Vec<&str> = text.split_ascii_whitespace().collect();
        let [_weekday, day, month, year, clock, zone] = parts.as_slice() else {
            return None;
        };
        if *zone != "GMT" {
            return None;
        }
        let months = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let month = months.iter().position(|m| m == month)? as i64 + 1;
        let day: i64 = day.parse().ok()?;
        let year: i64 = year.parse().ok()?;
        let mut clock_parts = clock.split(':');
        let hour: i64 = clock_parts.next()?.parse().ok()?;
        let minute: i64 = clock_parts.next()?.parse().ok()?;
        let second: i64 = clock_parts.next()?.parse().ok()?;
        if clock_parts.next().is_some() {
            return None;
        }
        // Days since 1970-01-01 in the proleptic Gregorian calendar.
        let y = if month <= 2 { year - 1 } else { year };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let mp = (month + 9) % 12;
        let doy = (153 * mp + 2) / 5 + day - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        let days = era * 146_097 + doe - 719_468;
        Some(Time::from_time_t(
            days * 86_400 + hour * 3_600 + minute * 60 + second,
        ))
    }

    /// The network dependencies: a real date parser, the fixed clock, and no
    /// histograms or MIME types, which these checks do not read.
    struct TestDeps;

    impl ResponseHeadersDeps for TestDeps {
        fn time_from_utc_string(&self, text: &[u8]) -> Option<Time> {
            parse_http_date(text)
        }
        fn time_from_string(&self, text: &[u8]) -> Option<Time> {
            // The tests run with UTC as the local time zone.
            parse_http_date(text)
        }
        fn parse_content_type(
            &self,
            _value: &[u8],
            _mime_type: &mut Vec<u8>,
            _charset: &mut Vec<u8>,
            _had_charset: &mut bool,
        ) {
        }
        fn cache_control_immutable_enabled(&self) -> bool {
            false
        }
        fn record_enumeration(
            &self,
            _histogram: &str,
            _sample: HttpStatusCode,
            _boundary: HttpStatusCode,
        ) {
        }
    }

    impl EligibilityDeps for TestDeps {
        fn now(&self) -> Time {
            Time::from_time_t(1_000_000_000)
        }
    }

    const DEPS: TestDeps = TestDeps;

    /// `MakeHeaders()`: `HttpUtil::AssembleRawHeaders` of the raw text, in the
    /// serialized form that the head holds.
    fn make_headers(raw: &str) -> Option<MojomHeaders> {
        Some(MojomHeaders {
            headers: assemble_raw_headers(raw.as_bytes()),
        })
    }

    fn make_eligible_head() -> URLResponseHead {
        URLResponseHead {
            headers: make_headers("HTTP/1.1 200 OK\r\nCache-Control: max-age=3600\r\n\r\n"),
            ..URLResponseHead::default()
        }
    }

    /// Evaluates a `200 OK` response with only `header_lines` and no request
    /// authorization.
    fn evaluate_header(header_lines: &str) -> u32 {
        let head = URLResponseHead {
            headers: make_headers(&format!("HTTP/1.1 200 OK\r\n{header_lines}\r\n\r\n")),
            ..URLResponseHead::default()
        };
        evaluate_head_eligibility(&DEPS, &head, false)
    }

    /// Evaluates a fresh (`max-age=3600`) `200 OK` response with
    /// `extra_headers`.
    fn evaluate_fresh_header(extra_headers: &str) -> u32 {
        evaluate_header(&format!("Cache-Control: max-age=3600\r\n{extra_headers}"))
    }

    type R = EligibilityFailureReason;

    #[test]
    fn plain_cacheable_response_is_eligible() {
        let head = make_eligible_head();
        assert_eq!(evaluate_head_eligibility(&DEPS, &head, false), R::ELIGIBLE);
        assert_eq!(
            evaluate_eligibility(&DEPS, &head, false, 2 * MIN_ELIGIBLE_BODY_SIZE),
            R::ELIGIBLE
        );
    }

    #[test]
    fn response_types() {
        let mut head = make_eligible_head();
        head.response_type = FetchResponseType::kOpaque;
        assert_eq!(evaluate_head_eligibility(&DEPS, &head, false), R::ELIGIBLE);
        head.response_type = FetchResponseType::kCors;
        assert_eq!(evaluate_head_eligibility(&DEPS, &head, false), R::ELIGIBLE);
        head.response_type = FetchResponseType::kOpaqueRedirect;
        assert_eq!(
            evaluate_head_eligibility(&DEPS, &head, false),
            R::INVALID_RESPONSE_TYPE
        );
        head.response_type = FetchResponseType::kError;
        assert_eq!(
            evaluate_head_eligibility(&DEPS, &head, false),
            R::INVALID_RESPONSE_TYPE
        );
    }

    #[test]
    fn body_size_threshold() {
        let head = make_eligible_head();
        assert_eq!(evaluate_head_eligibility(&DEPS, &head, false), R::ELIGIBLE);
        assert_eq!(
            evaluate_body_eligibility(MIN_ELIGIBLE_BODY_SIZE - 1),
            R::BELOW_MIN_SIZE
        );
        assert_eq!(
            evaluate_body_eligibility(MIN_ELIGIBLE_BODY_SIZE),
            R::ELIGIBLE
        );
        assert_eq!(
            evaluate_eligibility(&DEPS, &head, false, MIN_ELIGIBLE_BODY_SIZE - 1),
            R::BELOW_MIN_SIZE
        );
        assert_eq!(
            evaluate_eligibility(&DEPS, &head, false, MIN_ELIGIBLE_BODY_SIZE),
            R::ELIGIBLE
        );
    }

    #[test]
    fn partial_content() {
        let mut range_request = make_eligible_head();
        range_request.has_range_requested = true;
        assert_eq!(
            evaluate_head_eligibility(&DEPS, &range_request, false),
            R::PARTIAL_CONTENT
        );

        let partial_response = URLResponseHead {
            headers: make_headers(
                "HTTP/1.1 206 Partial Content\r\nCache-Control: max-age=60\r\n\r\n",
            ),
            ..URLResponseHead::default()
        };
        assert_eq!(
            evaluate_head_eligibility(&DEPS, &partial_response, false),
            R::PARTIAL_CONTENT | R::NOT_CACHEABLE_STABLE
        );
    }

    #[test]
    fn non_ok_or_missing_headers() {
        let no_headers = URLResponseHead::default();
        assert_eq!(
            evaluate_head_eligibility(&DEPS, &no_headers, false),
            R::NOT_CACHEABLE_STABLE
        );

        let not_modified = URLResponseHead {
            headers: make_headers("HTTP/1.1 304 Not Modified\r\n\r\n"),
            ..make_eligible_head()
        };
        assert_eq!(
            evaluate_head_eligibility(&DEPS, &not_modified, false),
            R::NOT_CACHEABLE_STABLE
        );
    }

    #[test]
    fn cache_control_and_expires_headers() {
        assert_eq!(
            evaluate_header("Cache-Control: private, max-age=3600"),
            R::ELIGIBLE
        );
        assert_eq!(
            evaluate_header("Cache-Control: max-age=3600\r\nExpires: 0"),
            R::ELIGIBLE
        );
        // Freshness is `Expires - Date` rather than relative to the clock.
        assert_eq!(
            evaluate_header(
                "Date: Sun, 06 Nov 1994 08:49:37 GMT\r\n\
                 Expires: Sun, 06 Nov 1994 09:49:37 GMT"
            ),
            R::ELIGIBLE
        );
        assert_eq!(
            evaluate_header(
                "Date: Sun, 06 Nov 1994 08:49:37 GMT\r\n\
                 Last-Modified: Sat, 05 Nov 1994 08:49:37 GMT"
            ),
            R::ELIGIBLE
        );
        // A bare `200 OK` without freshness headers requires revalidation.
        assert_eq!(evaluate_header(""), R::NOT_CACHEABLE_STABLE);
        assert_eq!(
            evaluate_header("Cache-Control: no-store"),
            R::NOT_CACHEABLE_STABLE
        );
        assert_eq!(
            evaluate_header("Cache-Control: no-cache"),
            R::NOT_CACHEABLE_STABLE
        );
        assert_eq!(
            evaluate_header("Cache-Control: private, max-age=0"),
            R::NOT_CACHEABLE_STABLE
        );
        assert_eq!(
            evaluate_header("Cache-Control: max-age=00"),
            R::NOT_CACHEABLE_STABLE
        );
        assert_eq!(
            evaluate_header("Cache-Control: max-age= 0"),
            R::NOT_CACHEABLE_STABLE
        );
        assert_eq!(
            evaluate_header("Cache-Control: private\r\nExpires: 0"),
            R::NOT_CACHEABLE_STABLE
        );
        assert_eq!(evaluate_header("Expires: -1"), R::NOT_CACHEABLE_STABLE);
        assert_eq!(
            evaluate_header(
                "Date: Sun, 06 Nov 1994 08:49:37 GMT\r\n\
                 Expires: Thu, 01 Jan 1970 00:00:00 GMT"
            ),
            R::NOT_CACHEABLE_STABLE
        );
        assert_eq!(evaluate_header("Pragma: no-cache"), R::NOT_CACHEABLE_STABLE);
    }

    #[test]
    fn vary_headers() {
        assert_eq!(
            evaluate_fresh_header(
                "Vary: accept-encoding, Accept, Origin, \
                 Sec-Fetch-Dest, Sec-Fetch-Mode, Sec-Fetch-Site"
            ),
            R::ELIGIBLE
        );
        assert_eq!(
            evaluate_fresh_header("Vary: Accept-Encoding, "),
            R::ELIGIBLE
        );
        assert_eq!(evaluate_fresh_header("Vary: "), R::ELIGIBLE);
        assert_eq!(evaluate_fresh_header("Vary: *"), R::NOT_CACHEABLE_STABLE);
        assert_eq!(
            evaluate_fresh_header("Vary: Cookie"),
            R::NOT_CACHEABLE_STABLE
        );
        assert_eq!(
            evaluate_fresh_header("Vary: Accept-Encoding, Cookie"),
            R::NOT_CACHEABLE_STABLE
        );
    }

    #[test]
    fn authentication_is_not_stable() {
        let mut head = make_eligible_head();
        assert_eq!(
            evaluate_head_eligibility(&DEPS, &head, true),
            R::NOT_CACHEABLE_STABLE
        );
        head.did_use_server_http_auth = true;
        assert_eq!(
            evaluate_head_eligibility(&DEPS, &head, false),
            R::NOT_CACHEABLE_STABLE
        );
        assert_eq!(
            evaluate_fresh_header("WWW-Authenticate: Basic"),
            R::NOT_CACHEABLE_STABLE
        );
        assert_eq!(
            evaluate_fresh_header("Proxy-Authenticate: Basic"),
            R::NOT_CACHEABLE_STABLE
        );
    }

    #[test]
    fn reasons_combine() {
        let head = URLResponseHead {
            response_type: FetchResponseType::kError,
            headers: make_headers("HTTP/1.1 206 Partial Content\r\n\r\n"),
            ..URLResponseHead::default()
        };
        assert_eq!(
            evaluate_eligibility(&DEPS, &head, false, 1),
            R::INVALID_RESPONSE_TYPE
                | R::PARTIAL_CONTENT
                | R::NOT_CACHEABLE_STABLE
                | R::BELOW_MIN_SIZE
        );
    }
}
