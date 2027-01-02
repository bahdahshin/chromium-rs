// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/bad_message.{h,cc}`.
//!
//! The C++ records the histogram `Stability.BadMessageTerminated.Chrome` on the
//! global histogram sink and writes a log line and a trace event. Here the
//! histogram sink is a parameter, and the log line and the trace event are not
//! ported.

use chromium_base::metrics::Histograms;
use content_public_s3::render_process_host::{CrashReportMode, RenderProcessHost};

/// `bad_message::BadMessageReason`. The numbers are the values of the C++
/// enum, which the histogram records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum BadMessageReason {
    WrlhhLoggingStoppedBadState = 0,
    PphExtraPreviewMessage = 1,
    PmfInvalidInitiatorOrigin = 2,
    RfhInvalidWebUiController = 3,
    RfhDisplayCapturePermissionMissing = 4,
    MsfdMultipleClosuresOfFocusabilityWindow = 5,
    MsfdMultipleExplicitCallsToFocus = 6,
    ObsoletePvmScriptedPrintFencedFrame = 7,
    ObsoletePvmbScriptedPrintFencedFrame = 8,
    SsiCreateFencedFrame = 9,
    CcuSuperfluousBind = 10,
    RfhInvalidWebFrameUrl = 11,
    ObsoletePvmPrintFencedFrame = 12,
    SagpcInvalidPermissionRequestContext = 13,
    ObsoleteTlsapcInvalidPermissionRequestContext = 14,
    CcbcGoogleChromeScheme = 15,
    PwcBridgeUnqualifiedFrame = 16,
    PvmbScriptedPrintSandboxedFrame = 17,
}

/// `bad_message::BAD_MESSAGE_MAX`: the number of reasons, which the C++ uses
/// as the bucket count of the histogram.
pub const BAD_MESSAGE_MAX: i32 = 18;

impl BadMessageReason {
    /// The value that the C++ passes to `base::UmaHistogramSparse`.
    pub fn as_sample(self) -> i64 {
        i64::from(self as i32)
    }
}

/// Name of the histogram that `LogBadMessage` records.
pub const BAD_MESSAGE_TERMINATED_HISTOGRAM: &str = "Stability.BadMessageTerminated.Chrome";

/// `LogBadMessage`: records the reason in the histogram. The log line is not
/// ported.
fn log_bad_message(histograms: &Histograms, reason: BadMessageReason) {
    histograms.record(BAD_MESSAGE_TERMINATED_HISTOGRAM, reason.as_sample());
}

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

/// `ReceivedBadMessage`: records the reason, then shuts the renderer process down
/// and asks for a crash dump.
pub fn received_bad_message<H: BadMessageHost + ?Sized>(
    host: &H,
    histograms: &Histograms,
    reason: BadMessageReason,
) {
    log_bad_message(histograms, reason);
    host.shutdown_for_bad_message(CrashReportMode::GenerateCrashDump);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A host that records the crash report mode of each shutdown.
    #[derive(Default)]
    struct FakeHost {
        shutdowns: RefCell<Vec<CrashReportMode>>,
    }

    impl BadMessageHost for FakeHost {
        fn shutdown_for_bad_message(&self, crash_report_mode: CrashReportMode) {
            self.shutdowns.borrow_mut().push(crash_report_mode);
        }
    }

    #[test]
    fn reason_values_match_the_cpp_enum() {
        assert_eq!(BadMessageReason::WrlhhLoggingStoppedBadState.as_sample(), 0);
        assert_eq!(BadMessageReason::PphExtraPreviewMessage.as_sample(), 1);
        assert_eq!(BadMessageReason::CcuSuperfluousBind.as_sample(), 10);
        assert_eq!(
            BadMessageReason::PvmbScriptedPrintSandboxedFrame.as_sample(),
            17
        );
        assert_eq!(i64::from(BAD_MESSAGE_MAX), 18);
    }

    #[test]
    fn received_bad_message_records_reason_and_shuts_down_with_crash_dump() {
        let host = FakeHost::default();
        let histograms = Histograms::default();
        received_bad_message(&host, &histograms, BadMessageReason::RfhInvalidWebFrameUrl);

        assert_eq!(
            histograms.samples(BAD_MESSAGE_TERMINATED_HISTOGRAM),
            vec![11]
        );
        assert_eq!(
            *host.shutdowns.borrow(),
            vec![CrashReportMode::GenerateCrashDump]
        );
    }

    #[test]
    fn each_call_records_one_sample() {
        let host = FakeHost::default();
        let histograms = Histograms::default();
        received_bad_message(&host, &histograms, BadMessageReason::CcbcGoogleChromeScheme);
        received_bad_message(&host, &histograms, BadMessageReason::CcbcGoogleChromeScheme);
        assert_eq!(histograms.count(BAD_MESSAGE_TERMINATED_HISTOGRAM, 15), 2);
        assert_eq!(host.shutdowns.borrow().len(), 2);
    }
}
