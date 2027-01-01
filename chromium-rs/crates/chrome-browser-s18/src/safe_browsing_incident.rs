// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/safe_browsing/incident_reporting/incident.h` and
//! `incident.cc`.

use chromium_base::time::Time;
use chromium_proto::components::safe_browsing::core::common::proto::csd::ClientIncidentReport_IncidentData;

/// `safe_browsing::IncidentType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IncidentType {
    // Start with 1 rather than zero; otherwise there won't be enough buckets
    // for the histogram.
    TrackedPreference = 1,
    BinaryIntegrity = 2,
    ObsoleteBlocklistLoad = 3,
    ObsoleteOmniboxInteraction = 4,
    ObsoleteVariationsSeedSignature = 5,
    ResourceRequest = 6,
    ObsoleteSuspiciousModule = 7,
    // Values for new incident types go here.
}

/// `safe_browsing::IncidentType::NUM_TYPES`.
pub const NUM_TYPES: i32 = 8;

/// `safe_browsing::Incident`: an interface that each kind of incident
/// implements. The payload is held by [`IncidentBase`].
pub trait Incident {
    /// Returns the type of the incident.
    fn get_type(&self) -> IncidentType;

    /// Returns a key that identifies a particular instance among the type's
    /// possibilities.
    fn get_key(&self) -> String;

    /// Returns a computed fingerprint of the payload. Incidents of the same
    /// incident must result in the same digest.
    fn compute_digest(&self) -> u32;

    /// Returns the incident's payload, which the incident no longer has
    /// afterwards.
    fn take_payload(&mut self) -> Option<Box<ClientIncidentReport_IncidentData>>;
}

/// The part of `safe_browsing::Incident` that is not virtual: the payload, which
/// an implementation of [`Incident`] holds.
#[derive(Debug, Default)]
pub struct IncidentBase {
    payload: Option<Box<ClientIncidentReport_IncidentData>>,
}

impl IncidentBase {
    /// `Incident::Incident()`: constructs the payload with an empty protobuf,
    /// setting its incident time to `now`.
    pub fn new(now: Time) -> IncidentBase {
        let payload = ClientIncidentReport_IncidentData {
            incident_time_msec: Some(in_milliseconds_since_unix_epoch(now)),
            ..Default::default()
        };
        IncidentBase {
            payload: Some(Box::new(payload)),
        }
    }

    /// `Incident::TakePayload()`.
    pub fn take_payload(&mut self) -> Option<Box<ClientIncidentReport_IncidentData>> {
        self.payload.take()
    }

    /// `Incident::payload()`.
    ///
    /// # Panics
    ///
    /// Panics if the payload was taken, as the C++ `CHECK` does.
    pub fn payload(&self) -> &ClientIncidentReport_IncidentData {
        match &self.payload {
            Some(payload) => payload,
            None => panic!("Incident: the payload was taken"),
        }
    }

    /// `Incident::payload()`, for writing.
    ///
    /// # Panics
    ///
    /// Panics if the payload was taken, as the C++ `CHECK` does.
    pub fn payload_mut(&mut self) -> &mut ClientIncidentReport_IncidentData {
        match &mut self.payload {
            Some(payload) => payload,
            None => panic!("Incident: the payload was taken"),
        }
    }
}

/// `base::Time::InMillisecondsSinceUnixEpoch()`.
fn in_milliseconds_since_unix_epoch(time: Time) -> i64 {
    (time - Time::UNIX_EPOCH).in_millis()
}

#[cfg(test)]
mod tests {
    use chromium_base::time::TimeDelta;

    use super::*;

    #[test]
    fn new_sets_incident_time_in_milliseconds() {
        let now = Time::UNIX_EPOCH + TimeDelta::from_millis(1_234_567);
        let base = IncidentBase::new(now);
        assert_eq!(base.payload().incident_time_msec, Some(1_234_567));
        assert_eq!(IncidentType::TrackedPreference as i32, 1);
        assert_eq!(IncidentType::ObsoleteSuspiciousModule as i32, 7);
        assert_eq!(NUM_TYPES, 8);
    }

    #[test]
    fn take_payload_gives_it_once() {
        let mut base = IncidentBase::new(Time::UNIX_EPOCH);
        assert!(base.take_payload().is_some());
        assert!(base.take_payload().is_none());
    }

    #[test]
    #[should_panic]
    fn payload_after_take_panics() {
        let mut base = IncidentBase::new(Time::UNIX_EPOCH);
        let _ = base.take_payload();
        let _ = base.payload();
    }
}
