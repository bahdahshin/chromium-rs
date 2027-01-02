// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/one_time_tokens/core/browser/gmail_otp_sender_domain_matcher.{h,cc}`.
//!
//! [`GmailOtpSenderDomainMatcher`] determines how the domain of an email
//! sender relates to the origin of the frame that a one-time password would be
//! filled into.
//!
//! The C++ `url_formatter::StripWWW` reads the global state of the process, so
//! it is a [`WwwStripper`] that the caller supplies. The IDNA converter is an
//! `Rc<dyn Idna>` for the same reason.

use std::cell::Cell;
use std::fmt;
use std::rc::Rc;

use components_affiliations_s1::match_type::MatchType;
use components_skills_s1::domain_relation_checker::DomainRelationChecker;
use third_party_api::icu::Idna;
use url_s3::origin::Origin;
use url_s3::scheme_host_port::SchemeHostPort;
use url_s3::url_canon_stdurl::default_port_for_scheme;

/// `GmailOtpSenderDomainMatchType`: the relation between the domain of the
/// sender and the origin of the frame. The values are recorded in histograms,
/// so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum GmailOtpSenderDomainMatchType {
    Unknown = 0,
    NoMatch = 1,
    Grouped = 2,
    Psl = 3,
    GroupedAndPsl = 4,
    Exact = 5,
    Affiliated = 6,
    FrameIsWwwPsl = 7,
}

impl GmailOtpSenderDomainMatchType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::FrameIsWwwPsl;
}

/// The names that `operator<<` prints.
impl fmt::Display for GmailOtpSenderDomainMatchType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Unknown => "kUnknown",
            Self::NoMatch => "kNoMatch",
            Self::Grouped => "kGrouped",
            Self::Psl => "kPsl",
            Self::GroupedAndPsl => "kGroupedAndPsl",
            Self::Exact => "kExact",
            Self::Affiliated => "kAffiliated",
            Self::FrameIsWwwPsl => "kFrameIsWwwPsl",
        };
        f.write_str(name)
    }
}

/// `url_formatter::StripWWW`: removes a `www.` prefix from a host where that
/// is eligible, and leaves other hosts as they are. The host is ASCII in the
/// canonical form of an origin.
pub trait WwwStripper {
    fn strip_www(&self, host: &[u8]) -> Vec<u8>;
}

/// The callback that receives the match type of a check.
pub type ResultCallback = Box<dyn FnOnce(GmailOtpSenderDomainMatchType)>;

/// `GmailOtpSenderDomainMatcher`.
///
/// The frame origin is fixed for the lifetime of the matcher. The matcher does
/// not decide whether a relation is good enough to fill the frame.
///
/// Dropping the matcher cancels its checks that are still in flight: their
/// callbacks are dropped without running.
pub struct GmailOtpSenderDomainMatcher {
    domain_relation_checker: Rc<DomainRelationChecker>,
    idna: Rc<dyn Idna>,
    www_stripper: Rc<dyn WwwStripper>,
    otp_frame_origin: Origin,
    /// The number of checks in flight. The callbacks of the checks hold a
    /// `Weak` to it, which stops working when the matcher is dropped.
    pending_checks: Rc<Cell<usize>>,
}

impl GmailOtpSenderDomainMatcher {
    /// The C++ class has two constructors, one that takes the
    /// `DomainRelationChecker` and one that borrows it. Here both share it
    /// through the `Rc`.
    pub fn new(
        domain_relation_checker: Rc<DomainRelationChecker>,
        otp_frame_origin: Origin,
        idna: Rc<dyn Idna>,
        www_stripper: Rc<dyn WwwStripper>,
    ) -> Self {
        Self {
            domain_relation_checker,
            idna,
            www_stripper,
            otp_frame_origin,
            pending_checks: Rc::new(Cell::new(0)),
        }
    }

    /// `Check`: determines how `sender_address` relates to the frame origin.
    /// `sender_address` is a full email address. An address without a domain
    /// part never matches, and non-HTTPS frame origins never match. The
    /// callback may run before this returns.
    ///
    /// # Panics
    ///
    /// If the frame origin is opaque, since no sender can relate to it.
    pub fn check(&self, sender_address: &str, callback: ResultCallback) {
        assert!(
            !self.otp_frame_origin.opaque(),
            "the frame origin must not be opaque"
        );
        // Email sender domains are matched as HTTPS origins. Non-HTTPS frame
        // origins never match, so that scheme-agnostic PSL checks cannot match
        // them.
        if self.otp_frame_origin.scheme() != b"https" {
            callback(GmailOtpSenderDomainMatchType::NoMatch);
            return;
        }

        let sender_domain = extract_email_domain(sender_address);
        let frame_tuple = self
            .otp_frame_origin
            .get_tuple_or_precursor_tuple_if_opaque()
            .clone();
        let sender_tuple = SchemeHostPort::new(
            &*self.idna,
            b"https",
            sender_domain.as_bytes(),
            default_port_for_scheme(b"https") as u16,
        );

        self.pending_checks.set(self.pending_checks.get() + 1);
        let pending_checks = Rc::downgrade(&self.pending_checks);
        let frame_origin = self.otp_frame_origin.clone();
        let idna = Rc::clone(&self.idna);
        let www_stripper = Rc::clone(&self.www_stripper);
        let sender_for_result = sender_tuple.clone();
        self.domain_relation_checker.check_scheme_host_port(
            &frame_tuple,
            &sender_tuple,
            Box::new(move |match_type| {
                // The matcher was dropped: the callback is dropped too.
                let Some(pending_checks) = pending_checks.upgrade() else {
                    return;
                };
                assert!(pending_checks.get() > 0, "no check is pending");
                pending_checks.set(pending_checks.get() - 1);
                let result = resolve_match_type(
                    match_type,
                    &frame_origin,
                    &sender_for_result,
                    &*idna,
                    &*www_stripper,
                );
                callback(result);
            }),
        );
    }

    /// The origin of the frame that the OTP would be filled into.
    pub fn otp_frame_origin(&self) -> &Origin {
        &self.otp_frame_origin
    }

    /// Whether a check is in flight.
    pub fn has_pending_checks(&self) -> bool {
        self.pending_checks.get() > 0
    }
}

/// `ExtractEmailDomain`: the part after the `@`, when there is exactly one
/// `@`. Otherwise the domain is empty.
fn extract_email_domain(email: &str) -> String {
    if email.is_empty() {
        return String::new();
    }
    let parts: Vec<&str> = email.split('@').collect();
    match parts.as_slice() {
        [_, domain] => (*domain).to_owned(),
        _ => String::new(),
    }
}

/// `ResolveMatchType`: the match type of the sender, from the match that the
/// domain relation checker found.
fn resolve_match_type(
    match_type: Option<MatchType>,
    otp_frame_origin: &Origin,
    sender_tuple: &SchemeHostPort,
    idna: &dyn Idna,
    www_stripper: &dyn WwwStripper,
) -> GmailOtpSenderDomainMatchType {
    let Some(match_type) = match_type else {
        return GmailOtpSenderDomainMatchType::NoMatch;
    };
    if match_type == MatchType::EXACT {
        return GmailOtpSenderDomainMatchType::Exact;
    }

    let value = match_type.bits();
    let has_psl = value & MatchType::PSL.bits() != 0;
    let has_grouped = value & MatchType::GROUPED.bits() != 0;
    let has_affiliated = value & MatchType::AFFILIATED.bits() != 0;

    if has_psl {
        let stripped_frame_host = www_stripper.strip_www(otp_frame_origin.host());
        let stripped_frame_tuple = SchemeHostPort::new(
            idna,
            otp_frame_origin.scheme(),
            &stripped_frame_host,
            otp_frame_origin.port(),
        );
        if stripped_frame_tuple == *sender_tuple {
            return GmailOtpSenderDomainMatchType::FrameIsWwwPsl;
        }
    }
    if has_affiliated {
        return GmailOtpSenderDomainMatchType::Affiliated;
    }
    if has_grouped && has_psl {
        return GmailOtpSenderDomainMatchType::GroupedAndPsl;
    }
    if has_psl {
        return GmailOtpSenderDomainMatchType::Psl;
    }
    if has_grouped {
        return GmailOtpSenderDomainMatchType::Grouped;
    }
    GmailOtpSenderDomainMatchType::Unknown
}
