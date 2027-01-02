// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/activity_reporter/activity_reporter.h`, and the disabled
//! reporter of `activity_reporter_no_impl.cc`.
//!
//! The enabled factory, `CreateActivityReporter`, is not ported: its
//! implementation is in `activity_reporter_impl.cc`, which is not in this
//! slice and is not in any crate.

#![allow(non_camel_case_types)]

/// `activity_reporter::InitialDateLastActiveState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitialDateLastActiveState {
    /// No DateLastActive is recorded yet (`kDateUnknown`, -2). This is expected
    /// once per fresh install. Repeats from the same client mean that the local
    /// state was lost.
    kUnknown = 0,
    /// `kDateFirstTime` (-1) was written in an earlier session, but no successful
    /// activity response was recorded since.
    kFirstTimeUnpersisted = 1,
    /// A valid `daynum` (0 or more) was stored in an earlier session.
    kPersisted = 2,
    /// Any other value (less than -2), which is unexpected or corrupt.
    kInvalid = 3,
}

impl InitialDateLastActiveState {
    /// `kMaxValue`.
    pub const K_MAX_VALUE: Self = Self::kInvalid;
}

/// `activity_reporter::ActivityReporter`: reports that the browser is used.
///
/// The C++ requires the calls on the sequence where the reporter was made. The
/// Rust trait has no such check, as the object is not `Send`.
pub trait ActivityReporter {
    /// `ReportActive()`: reports that the browser was used actively. It does not
    /// block, and the report may be sent later.
    fn report_active(&self);
}

/// `CreateActivityReporterDisabled()`: a reporter that does nothing.
pub fn create_activity_reporter_disabled() -> Box<dyn ActivityReporter> {
    Box::new(ActivityReporterNoImpl)
}

/// `ActivityReporterNoImpl`.
struct ActivityReporterNoImpl;

impl ActivityReporter for ActivityReporterNoImpl {
    fn report_active(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_header() {
        assert_eq!(InitialDateLastActiveState::kUnknown as i32, 0);
        assert_eq!(InitialDateLastActiveState::kFirstTimeUnpersisted as i32, 1);
        assert_eq!(InitialDateLastActiveState::kPersisted as i32, 2);
        assert_eq!(InitialDateLastActiveState::K_MAX_VALUE as i32, 3);
    }

    #[test]
    fn disabled_reporter_accepts_reports() {
        let reporter = create_activity_reporter_disabled();
        reporter.report_active();
        reporter.report_active();
    }
}
