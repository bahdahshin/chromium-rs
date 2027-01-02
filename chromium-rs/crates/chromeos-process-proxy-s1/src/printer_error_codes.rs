// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/printing/printer_error_codes.h` and `.cc`.

use printing_s1::printer_status::{PrinterStatus, Reason, Severity};

/// `chromeos::PrinterErrorCode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrinterErrorCode {
    NoError,
    PaperJam,
    OutOfPaper,
    OutOfInk,
    DoorOpen,
    PrinterUnreachable,
    TrayMissing,
    OutputFull,
    Stopped,
    FilterFailed,
    UnknownError,
    ClientUnauthorized,
    ExpiredCertificate,
}

/// `PrinterErrorCodeFromPrinterStatusReasons`. Only reasons of severity error
/// or warning are looked at. The first one that has an error code decides the
/// result.
pub fn printer_error_code_from_printer_status_reasons(
    printer_status: &PrinterStatus,
) -> PrinterErrorCode {
    for reason in &printer_status.reasons {
        if reason.severity != Severity::Error && reason.severity != Severity::Warning {
            continue;
        }
        match reason.reason {
            Reason::MediaEmpty | Reason::MediaNeeded => return PrinterErrorCode::OutOfPaper,
            Reason::MediaJam => return PrinterErrorCode::PaperJam,
            Reason::TonerEmpty
            | Reason::DeveloperEmpty
            | Reason::MarkerSupplyEmpty
            | Reason::MarkerWasteFull => return PrinterErrorCode::OutOfInk,
            Reason::TimedOut | Reason::Shutdown => return PrinterErrorCode::PrinterUnreachable,
            Reason::DoorOpen | Reason::CoverOpen | Reason::InterlockOpen => {
                return PrinterErrorCode::DoorOpen
            }
            Reason::InputTrayMissing | Reason::OutputTrayMissing => {
                return PrinterErrorCode::TrayMissing
            }
            Reason::OutputAreaFull | Reason::OutputAreaAlmostFull => {
                return PrinterErrorCode::OutputFull
            }
            Reason::Stopping | Reason::StoppedPartly | Reason::Paused | Reason::MovingToPaused => {
                return PrinterErrorCode::Stopped
            }
            Reason::CupsPkiExpired => return PrinterErrorCode::ExpiredCertificate,
            Reason::MediaLow
            | Reason::TonerLow
            | Reason::DeveloperLow
            | Reason::MarkerSupplyLow
            | Reason::MarkerWasteAlmostFull => {}
            _ => {}
        }
    }
    PrinterErrorCode::NoError
}
