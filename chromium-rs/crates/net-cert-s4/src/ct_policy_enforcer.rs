// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/ct_policy_enforcer.h` and `net/cert/ct_policy_enforcer.cc`.
//!
//! [`CtPolicyEnforcer`] is the interface. [`DefaultCtPolicyEnforcer`] is the
//! policy for applications without auto-update: it never complies and never
//! enforces anything.

use chromium_base::time::Time;
use net_cert_s2::signed_certificate_timestamp::SctList;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_ssl_s1::ct_policy_status::CtPolicyCompliance;
use net_ssl_s1::x509_certificate::X509Certificate;

/// `net::CTPolicyEnforcer`. Implementations are shared between threads, so the
/// trait requires `Send + Sync`.
pub trait CtPolicyEnforcer: Send + Sync {
    /// Returns the CT policy compliance of `cert` with the verified SCTs.
    /// `cert` may be absent, as the C++ pointer may be null.
    fn check_compliance(
        &self,
        cert: Option<&dyn X509Certificate>,
        verified_scts: &SctList,
        current_time: Time,
        net_log: &NetLogWithSource<'_>,
    ) -> CtPolicyCompliance;

    /// Returns the time that the log with `log_id` (the SHA-256 of its
    /// DER-encoded SPKI, as raw bytes) was disqualified, or `None` if it was not.
    fn get_log_disqualification_time(&self, log_id: &[u8]) -> Option<Time>;

    /// Returns true if Certificate Transparency enforcement is enabled.
    fn is_ct_enabled(&self) -> bool;

    /// Returns true if the supplied log data are fresh enough.
    fn is_log_data_timely(&self, current_time: Time) -> bool;
}

/// `net::DefaultCTPolicyEnforcer`.
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultCtPolicyEnforcer;

impl CtPolicyEnforcer for DefaultCtPolicyEnforcer {
    fn check_compliance(
        &self,
        _cert: Option<&dyn X509Certificate>,
        _verified_scts: &SctList,
        _current_time: Time,
        _net_log: &NetLogWithSource<'_>,
    ) -> CtPolicyCompliance {
        CtPolicyCompliance::BuildNotTimely
    }

    fn get_log_disqualification_time(&self, _log_id: &[u8]) -> Option<Time> {
        None
    }

    fn is_ct_enabled(&self) -> bool {
        false
    }

    fn is_log_data_timely(&self, _current_time: Time) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_enforcer_is_disabled() {
        let enforcer = DefaultCtPolicyEnforcer;
        let net_log = NetLogWithSource::default();
        let scts = SctList::new();
        assert!(!enforcer.is_ct_enabled());
        assert!(!enforcer.is_log_data_timely(Time::default()));
        assert_eq!(None, enforcer.get_log_disqualification_time(b"log"));
        assert_eq!(
            CtPolicyCompliance::BuildNotTimely,
            enforcer.check_compliance(None, &scts, Time::default(), &net_log)
        );
    }
}
