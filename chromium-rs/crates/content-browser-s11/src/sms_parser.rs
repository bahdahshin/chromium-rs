// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/sms/sms_parser.{h,cc}`: the parser of SMS one-time
//! passcodes.
//!
//! The C++ matches `kOtpFormatRegex` with RE2. This file has the same matcher
//! for that one fixed pattern, written out by hand, so no regular expression
//! engine is needed. The pattern is
//!
//! ```text
//! (?:^|\s)@([a-zA-Z0-9.-]+) #([^#\s]+)(?: @([a-zA-Z0-9.-]+))?
//! ```
//!
//! where `\s` is RE2's `[\t\n\f\r ]`. The match that RE2 finds is the leftmost
//! one, and each greedy repetition is followed by a character that cannot
//! continue it, so no backtracking is needed. The URL parser is the
//! `UrlFunctions` of the caller. The input is `&str`: an SMS is text, and the
//! Mojo string that carries it is UTF-8.

use net_base_s1::url_util::{host_string_is_localhost, parse_host_and_port};
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

#[cfg(test)]
mod tests;

/// `SmsParser::SmsParsingStatus`. The values are persisted to logs, so they
/// are not to be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum SmsParsingStatus {
    Parsed = 0,
    OtpFormatRegexNotMatch = 1,
    HostAndPortNotParsed = 2,
    GurlNotValid = 3,
}

impl SmsParsingStatus {
    /// `kMaxValue`, which is the last entry.
    pub const MAX_VALUE: SmsParsingStatus = SmsParsingStatus::GurlNotValid;
}

/// `SmsParser::Result`: the origins and the code of a parsed SMS, or the
/// reason it could not be parsed.
#[derive(Clone, Debug)]
pub struct SmsParserResult {
    /// The origin of the page that made the OTP request.
    pub top_origin: Origin,
    /// The origin of the cross-origin ancestor of that page, if there is one.
    /// It is opaque otherwise.
    pub embedded_origin: Origin,
    /// The one-time code.
    pub one_time_code: String,
    /// Whether the parsing succeeded, and if not, why.
    pub parsing_status: SmsParsingStatus,
}

impl SmsParserResult {
    /// `Result(SmsParsingStatus)`: a failed result.
    ///
    /// # Panics
    ///
    /// Panics if `status` is [`SmsParsingStatus::Parsed`], as the C++ `CHECK`
    /// does.
    fn failed(status: SmsParsingStatus) -> Self {
        assert!(
            status != SmsParsingStatus::Parsed,
            "a failed result has a failure status"
        );
        Self {
            top_origin: Origin::new(),
            embedded_origin: Origin::new(),
            one_time_code: String::new(),
            parsing_status: status,
        }
    }

    /// `Result(top_origin, embedded_origin, one_time_code)`: a parsed result.
    fn parsed(top_origin: Origin, embedded_origin: Origin, one_time_code: &str) -> Self {
        Self {
            top_origin,
            embedded_origin,
            one_time_code: one_time_code.to_string(),
            parsing_status: SmsParsingStatus::Parsed,
        }
    }

    /// `IsValid`: whether the parsing succeeded.
    pub fn is_valid(&self) -> bool {
        self.parsing_status == SmsParsingStatus::Parsed
    }

    /// `TakeOriginList`: the embedded origin, if it is not opaque, followed by
    /// the top origin.
    ///
    /// # Panics
    ///
    /// Panics if the result is not valid, as the C++ `CHECK` does.
    pub fn take_origin_list(self) -> Vec<Origin> {
        assert!(self.is_valid(), "TakeOriginList needs a valid result");
        let mut origin_list = Vec::new();
        if !self.embedded_origin.opaque() {
            origin_list.push(self.embedded_origin);
        }
        origin_list.push(self.top_origin);
        origin_list
    }
}

/// `SmsParser`: parses the text of an SMS with a one-time passcode.
pub struct SmsParser(());

/// The three captures of the OTP format regex.
struct OtpMatch<'a> {
    top_domain: &'a str,
    otp: &'a str,
    /// Empty if the optional embedded domain did not match.
    embedded_domain: &'a str,
}

/// `[a-zA-Z0-9.-]`.
fn is_domain_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'-'
}

/// RE2's `\s`: `[\t\n\f\r ]`.
fn is_re2_space(byte: u8) -> bool {
    matches!(byte, b'\t' | b'\n' | 0x0c | b'\r' | b' ')
}

/// The length of the longest prefix of `bytes` whose bytes satisfy `keep`.
fn run_len(bytes: &[u8], keep: impl Fn(u8) -> bool) -> usize {
    bytes.iter().take_while(|&&byte| keep(byte)).count()
}

/// Matches the rest of the pattern after the `@` at byte index `at`. Returns
/// `None` if the text does not match from there.
fn match_after_at(text: &str, at: usize) -> Option<OtpMatch<'_>> {
    let bytes = text.as_bytes();

    // `@([a-zA-Z0-9.-]+)`. The run is greedy, and a space must follow it.
    let top_start = at + 1;
    let top_end = top_start + run_len(bytes.get(top_start..)?, is_domain_byte);
    if top_end == top_start {
        return None;
    }

    // ` #`
    if bytes.get(top_end) != Some(&b' ') || bytes.get(top_end + 1) != Some(&b'#') {
        return None;
    }

    // `([^#\s]+)`: the longest run that is neither `#` nor a space.
    let otp_start = top_end + 2;
    let otp_end = otp_start
        + run_len(bytes.get(otp_start..)?, |byte| {
            byte != b'#' && !is_re2_space(byte)
        });
    if otp_end == otp_start {
        return None;
    }

    // `(?: @([a-zA-Z0-9.-]+))?`
    let mut embedded_domain = "";
    if bytes.get(otp_end) == Some(&b' ') && bytes.get(otp_end + 1) == Some(&b'@') {
        let embedded_start = otp_end + 2;
        let embedded_end = embedded_start
            + run_len(
                bytes.get(embedded_start..).unwrap_or_default(),
                is_domain_byte,
            );
        if embedded_end > embedded_start {
            embedded_domain = text.get(embedded_start..embedded_end)?;
        }
    }

    Some(OtpMatch {
        top_domain: text.get(top_start..top_end)?,
        otp: text.get(otp_start..otp_end)?,
        embedded_domain,
    })
}

/// The leftmost match of the OTP format regex in `text`.
///
/// The match starts either at the beginning of the text, with the `@`, or at a
/// space character that is followed by `@`. Starts are tried from left to
/// right.
fn find_otp_format(text: &str) -> Option<OtpMatch<'_>> {
    let bytes = text.as_bytes();
    if bytes.first() == Some(&b'@') {
        if let Some(found) = match_after_at(text, 0) {
            return Some(found);
        }
    }
    for (index, &byte) in bytes.iter().enumerate() {
        if is_re2_space(byte) && bytes.get(index + 1) == Some(&b'@') {
            if let Some(found) = match_after_at(text, index + 1) {
                return Some(found);
            }
        }
    }
    None
}

/// `ParseDomain`: the URL of `domain`, which is `host[:port]`. Localhost is
/// http, and every other host is https.
fn parse_domain<U: UrlFunctions>(deps: &U, domain: &str) -> Result<GURL, SmsParsingStatus> {
    let Some((host, _port)) = parse_host_and_port(domain) else {
        return Err(SmsParsingStatus::HostAndPortNotParsed);
    };

    // Localhost is expected to be http.
    let scheme = if host_string_is_localhost(&host) {
        "http://"
    } else {
        "https://"
    };

    let gurl = GURL::from_bytes(deps, format!("{scheme}{domain}").as_bytes());
    if !gurl.is_valid() {
        return Err(SmsParsingStatus::GurlNotValid);
    }
    Ok(gurl)
}

impl SmsParser {
    /// `SmsParser::Parse`: parses the text of an SMS.
    ///
    /// # Panics
    ///
    /// Panics where the C++ `CHECK`s fail. After a domain has parsed to a
    /// valid URL, its origin is not opaque.
    pub fn parse<U: UrlFunctions>(deps: &U, sms: &str) -> SmsParserResult {
        let Some(found) = find_otp_format(sms) else {
            return SmsParserResult::failed(SmsParsingStatus::OtpFormatRegexNotMatch);
        };

        let top_gurl = match parse_domain(deps, found.top_domain) {
            Ok(gurl) => gurl,
            Err(status) => return SmsParserResult::failed(status),
        };
        assert!(top_gurl.is_valid(), "the top URL is valid");

        let top_origin = Origin::create(deps, &top_gurl);
        assert!(!top_origin.opaque(), "the top origin is not opaque");

        if found.embedded_domain.is_empty() {
            return SmsParserResult::parsed(top_origin, Origin::new(), found.otp);
        }

        let embedded_gurl = match parse_domain(deps, found.embedded_domain) {
            Ok(gurl) => gurl,
            Err(status) => return SmsParserResult::failed(status),
        };
        assert!(embedded_gurl.is_valid(), "the embedded URL is valid");

        let embedded_origin = Origin::create(deps, &embedded_gurl);
        assert!(
            !embedded_origin.opaque(),
            "the embedded origin is not opaque"
        );
        SmsParserResult::parsed(top_origin, embedded_origin, found.otp)
    }
}
