// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/printer_status.h` and `printing/printer_status.cc`.
//!
//! `ipp_pstate_t` is a CUPS type, and the CUPS header is not in this slice.
//! It is kept as its integer value, as `IppPstate`.

/// `ipp_pstate_t`, the printer state of IPP: 3 idle, 4 processing and 5
/// stopped in CUPS.
pub type IppPstate = i32;

/// `PrinterStatus::PrinterReason::Reason`. The values are recorded in UMA
/// histograms and must not be reordered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Reason {
    UnknownReason = 0,
    None = 1,
    MediaNeeded = 2,
    MediaJam = 3,
    MovingToPaused = 4,
    Paused = 5,
    Shutdown = 6,
    ConnectingToDevice = 7,
    TimedOut = 8,
    Stopping = 9,
    StoppedPartly = 10,
    TonerLow = 11,
    TonerEmpty = 12,
    SpoolAreaFull = 13,
    CoverOpen = 14,
    InterlockOpen = 15,
    DoorOpen = 16,
    InputTrayMissing = 17,
    MediaLow = 18,
    MediaEmpty = 19,
    OutputTrayMissing = 20,
    OutputAreaAlmostFull = 21,
    OutputAreaFull = 22,
    MarkerSupplyLow = 23,
    MarkerSupplyEmpty = 24,
    MarkerWasteAlmostFull = 25,
    MarkerWasteFull = 26,
    FuserOverTemp = 27,
    FuserUnderTemp = 28,
    OpcNearEol = 29,
    OpcLifeOver = 30,
    DeveloperLow = 31,
    DeveloperEmpty = 32,
    InterpreterResourceUnavailable = 33,
    CupsPkiExpired = 34,
}

impl Reason {
    /// `kMaxValue`: the last value.
    pub const MAX_VALUE: Self = Self::CupsPkiExpired;
}

/// `PrinterStatus::PrinterReason::Severity`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    UnknownSeverity,
    Report,
    Warning,
    Error,
}

/// `PrinterStatus::PrinterReason`: one of the printer-state-reasons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrinterReason {
    /// The reason.
    pub reason: Reason,
    /// Severity of the state-reason.
    pub severity: Severity,
}

impl PrinterReason {
    /// `ReasonName`: the IPP name of the reason.
    pub fn reason_name(&self) -> &'static str {
        match self.reason {
            Reason::UnknownReason => "unknown",
            Reason::None => "none",
            Reason::MediaNeeded => "media-needed",
            Reason::MediaJam => "media-jam",
            Reason::MovingToPaused => "moving-to-paused",
            Reason::Paused => "paused",
            Reason::Shutdown => "shutdown",
            Reason::ConnectingToDevice => "connecting-to-device",
            Reason::TimedOut => "timed-out",
            Reason::Stopping => "stopping",
            Reason::StoppedPartly => "stopped-partly",
            Reason::TonerLow => "toner-low",
            Reason::TonerEmpty => "toner-empty",
            Reason::SpoolAreaFull => "spool-area-full",
            Reason::CoverOpen => "cover-open",
            Reason::InterlockOpen => "interlock-open",
            Reason::DoorOpen => "door-open",
            Reason::InputTrayMissing => "input-tray-missing",
            Reason::MediaLow => "media-low",
            Reason::MediaEmpty => "media-empty",
            Reason::OutputTrayMissing => "output-tray-missing",
            Reason::OutputAreaAlmostFull => "output-area-almost-full",
            Reason::OutputAreaFull => "output-area-full",
            Reason::MarkerSupplyLow => "marker-supply-low",
            Reason::MarkerSupplyEmpty => "marker-supply-empty",
            Reason::MarkerWasteAlmostFull => "marker-waste-almost-full",
            Reason::MarkerWasteFull => "marker-waste-full",
            Reason::FuserOverTemp => "fuser-over-temp",
            Reason::FuserUnderTemp => "fuser-under-temp",
            Reason::OpcNearEol => "opc-near-eol",
            Reason::OpcLifeOver => "opc-life-over",
            Reason::DeveloperLow => "developer-low",
            Reason::DeveloperEmpty => "developer-empty",
            Reason::InterpreterResourceUnavailable => "interpreter-resource-unavailable",
            Reason::CupsPkiExpired => "cups-pki-expired",
        }
    }

    /// `SeverityName`: the name of the severity.
    pub fn severity_name(&self) -> &'static str {
        match self.severity {
            Severity::UnknownSeverity => "unknown",
            Severity::Report => "report",
            Severity::Warning => "warning",
            Severity::Error => "error",
        }
    }
}

/// `PrinterStatus`: the state of a printer, from CUPS.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrinterStatus {
    /// printer-state
    pub state: IppPstate,
    /// printer-state-reasons
    pub reasons: Vec<PrinterReason>,
    /// printer-state-message
    pub message: String,
}

impl PrinterStatus {
    /// `AllReasonsAsString`: each reason as `name/severity`, joined by `;`.
    pub fn all_reasons_as_string(&self) -> String {
        self.reasons
            .iter()
            .map(|reason| format!("{}/{}", reason.reason_name(), reason.severity_name()))
            .collect::<Vec<_>>()
            .join(";")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_reasons_as_string() {
        let status = PrinterStatus {
            state: 3,
            reasons: vec![
                PrinterReason {
                    reason: Reason::MediaJam,
                    severity: Severity::Error,
                },
                PrinterReason {
                    reason: Reason::None,
                    severity: Severity::Report,
                },
            ],
            message: String::new(),
        };
        assert_eq!(
            status.all_reasons_as_string(),
            "media-jam/error;none/report"
        );
        assert_eq!(PrinterStatus::default().all_reasons_as_string(), "");
    }

    #[test]
    fn names() {
        assert_eq!(Reason::MAX_VALUE, Reason::CupsPkiExpired);
        assert_eq!(Reason::CupsPkiExpired as i32, 34);
        let unknown = PrinterReason {
            reason: Reason::UnknownReason,
            severity: Severity::UnknownSeverity,
        };
        assert_eq!(unknown.reason_name(), "unknown");
        assert_eq!(unknown.severity_name(), "unknown");
    }
}
