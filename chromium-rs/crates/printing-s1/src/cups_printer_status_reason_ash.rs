// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/cups_printer_status_reason_ash.h`. Chromium OS only.

/// `printing::CupsPrinterStatusReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CupsPrinterStatusReason {
    UnknownReason = 0,
    DeviceError = 1,
    DoorOpen = 2,
    LowOnInk = 3,
    LowOnPaper = 4,
    /// Reserved.
    NoError = 5,
    OutOfInk = 6,
    OutOfPaper = 7,
    OutputAreaAlmostFull = 8,
    OutputFull = 9,
    PaperJam = 10,
    Paused = 11,
    PrinterQueueFull = 12,
    PrinterUnreachable = 13,
    Stopped = 14,
    TrayMissing = 15,
    ExpiredCertificate = 16,
}

/// `printing::CupsPrinterStatusSeverity`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CupsPrinterStatusSeverity {
    UnknownSeverity = 0,
    Report = 1,
    Warning = 2,
    Error = 3,
}
