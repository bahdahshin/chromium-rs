// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/printing/printing_constants.h`.

/// Outcome of a print attempt. This enum is used in histograms, so the values
/// must not change. The C++ enum is listed in `enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum PrintAttemptOutcome {
    CancelledPrintButtonDisabled = 0,
    CancelledNoPrintersAvailable = 1,
    CancelledOtherPrintersAvailable = 2,
    CancelledPrinterErrorStatus = 3,
    CancelledPrinterGoodStatus = 4,
    CancelledPrinterUnknownStatus = 5,
    PdfPrintAttempted = 6,
    PrintJobSuccessInitialPrinter = 7,
    PrintJobSuccessManuallySelectedPrinter = 8,
    PrintJobFailInitialPrinter = 9,
    PrintJobFailManuallySelectedPrinter = 10,
}

/// The last entry of [`PrintAttemptOutcome`], `kMaxValue` in C++.
pub const PRINT_ATTEMPT_OUTCOME_MAX_VALUE: PrintAttemptOutcome =
    PrintAttemptOutcome::PrintJobFailManuallySelectedPrinter;

/// Maximum size of a PPD file that we will accept, currently 250k.
pub const MAX_PPD_SIZE_BYTES: usize = 250 * 1024;

/// Printing protocol schemes.
pub const IPP_SCHEME: &str = "ipp";
pub const IPPS_SCHEME: &str = "ipps";
pub const USB_SCHEME: &str = "usb";
pub const HTTP_SCHEME: &str = "http";
pub const HTTPS_SCHEME: &str = "https";
pub const SOCKET_SCHEME: &str = "socket";
pub const LPD_SCHEME: &str = "lpd";

pub const IPP_PORT: i32 = 631;
/// IPPS commonly uses the HTTPS port despite the spec saying it should use the
/// IPP port.
pub const IPPS_PORT: i32 = 443;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn print_attempt_outcome_values_match_histograms() {
        assert_eq!(PrintAttemptOutcome::CancelledPrintButtonDisabled as u8, 0);
        assert_eq!(PrintAttemptOutcome::PdfPrintAttempted as u8, 6);
        assert_eq!(
            PrintAttemptOutcome::PrintJobFailManuallySelectedPrinter as u8,
            10
        );
        assert_eq!(
            PRINT_ATTEMPT_OUTCOME_MAX_VALUE,
            PrintAttemptOutcome::PrintJobFailManuallySelectedPrinter
        );
    }

    #[test]
    fn constants_have_the_cpp_values() {
        assert_eq!(MAX_PPD_SIZE_BYTES, 256_000);
        assert_eq!(IPP_SCHEME, "ipp");
        assert_eq!(IPPS_SCHEME, "ipps");
        assert_eq!(USB_SCHEME, "usb");
        assert_eq!(HTTP_SCHEME, "http");
        assert_eq!(HTTPS_SCHEME, "https");
        assert_eq!(SOCKET_SCHEME, "socket");
        assert_eq!(LPD_SCHEME, "lpd");
        assert_eq!(IPP_PORT, 631);
        assert_eq!(IPPS_PORT, 443);
    }
}
