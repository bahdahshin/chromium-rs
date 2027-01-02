// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/guest_view/browser/bad_message.{h,cc}`.
//!
//! The C++ writes a log line and records the reason in the sparse histogram
//! `Stability.BadMessageTerminated.GuestView`. Here the histogram goes to a
//! [`Histograms`] recorder that the caller passes in. The log line is not
//! ported.

use chromium_base::metrics::Histograms;
use content_public_s3::render_process_host::{CrashReportMode, RenderProcessHost};

/// The one call of `RenderProcessHost` that this file makes.
pub trait BadMessageHost {
    /// `ShutdownForBadMessage(CrashReportMode)`.
    fn shutdown_for_bad_message(&self, crash_report_mode: CrashReportMode);
}

impl<H: RenderProcessHost> BadMessageHost for H {
    fn shutdown_for_bad_message(&self, crash_report_mode: CrashReportMode) {
        RenderProcessHost::shutdown_for_bad_message(self, crash_report_mode);
    }
}

/// The name of the histogram that records the reasons.
pub const BAD_MESSAGE_TERMINATED_HISTOGRAM: &str = "Stability.BadMessageTerminated.GuestView";

/// `guest_view::bad_message::BadMessageReason`. The values are the C++ values,
/// which the histogram records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum BadMessageReason {
    GvmEmbedderForbiddenAccessToGuest = 0,
    GvmInvalidGuestviewType = 1,
    GvmfUnexpectedMessageBeforeGvmCreation = 2,
    GvmInvalidAttach = 3,
    GvmhGuestNotAvailableToAttach = 4,
}

/// `guest_view::bad_message::BAD_MESSAGE_MAX`.
pub const BAD_MESSAGE_MAX: i32 = 5;

impl BadMessageReason {
    /// The sample that the histogram records for this reason.
    pub fn as_sample(self) -> i64 {
        i64::from(self as i32)
    }
}

/// `ReceivedBadMessage(content::RenderProcessHost*, reason)`: records the
/// reason, then shuts the process down and asks for a crash dump.
pub fn received_bad_message<H: BadMessageHost + ?Sized>(
    host: &H,
    histograms: &Histograms,
    reason: BadMessageReason,
) {
    histograms.record(BAD_MESSAGE_TERMINATED_HISTOGRAM, reason.as_sample());
    host.shutdown_for_bad_message(CrashReportMode::GenerateCrashDump);
}

/// `ReceivedBadMessage(content::ChildProcessId, reason)`. The caller passes the
/// host that `RenderProcessHost::FromID` found. Nothing is recorded and nothing
/// is shut down when it found none, as in the C++.
pub fn received_bad_message_by_id<H: BadMessageHost + ?Sized>(
    host: Option<&H>,
    histograms: &Histograms,
    reason: BadMessageReason,
) {
    if let Some(host) = host {
        received_bad_message(host, histograms, reason);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A host that records the crash report mode of each shutdown.
    #[derive(Default)]
    struct RecordingHost {
        modes: RefCell<Vec<CrashReportMode>>,
    }

    impl BadMessageHost for RecordingHost {
        fn shutdown_for_bad_message(&self, crash_report_mode: CrashReportMode) {
            self.modes.borrow_mut().push(crash_report_mode);
        }
    }

    #[test]
    fn records_the_reason_and_shuts_the_host_down() {
        let host = RecordingHost::default();
        let histograms = Histograms::default();
        received_bad_message(&host, &histograms, BadMessageReason::GvmInvalidAttach);
        assert_eq!(histograms.count(BAD_MESSAGE_TERMINATED_HISTOGRAM, 3), 1);
        assert_eq!(
            host.modes.borrow().as_slice(),
            [CrashReportMode::GenerateCrashDump]
        );
    }

    #[test]
    fn a_missing_host_records_nothing() {
        let histograms = Histograms::default();
        received_bad_message_by_id::<RecordingHost>(
            None,
            &histograms,
            BadMessageReason::GvmInvalidGuestviewType,
        );
        assert_eq!(histograms.total(BAD_MESSAGE_TERMINATED_HISTOGRAM), 0);
    }

    #[test]
    fn a_found_host_is_used() {
        let host = RecordingHost::default();
        let histograms = Histograms::default();
        received_bad_message_by_id(
            Some(&host),
            &histograms,
            BadMessageReason::GvmhGuestNotAvailableToAttach,
        );
        assert_eq!(histograms.count(BAD_MESSAGE_TERMINATED_HISTOGRAM, 4), 1);
        assert_eq!(host.modes.borrow().len(), 1);
        assert_eq!(BAD_MESSAGE_MAX, 5);
    }
}
