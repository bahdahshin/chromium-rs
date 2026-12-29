// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/backend/print_backend_consts.h` and `.cc`, for ChromeOS
//! and Linux. Only `kLocationTagName`, which is for Windows, is not ported. The
//! CUPS names are ported for every build that sets `USE_CUPS`, which Linux and
//! ChromeOS do.

/// `kCUPSEnterprisePrinter` (ChromeOS).
pub const CUPS_ENTERPRISE_PRINTER: &str = "cupsEnterprisePrinter";
/// `kValueFalse` (ChromeOS).
pub const VALUE_FALSE: &str = "false";
/// `kValueTrue` (ChromeOS).
pub const VALUE_TRUE: &str = "true";
/// `kPrinterStatus` (ChromeOS).
pub const PRINTER_STATUS: &str = "printerStatus";

/// `kDriverInfoTagName` (`USE_CUPS`).
pub const DRIVER_INFO_TAG_NAME: &str = "system_driverinfo";
/// `kDriverNameTagName` (`USE_CUPS`).
pub const DRIVER_NAME_TAG_NAME: &str = "printer-make-and-model";
/// `kCUPSOptDeviceUri` (`USE_CUPS`).
pub const CUPS_OPT_DEVICE_URI: &str = "device-uri";
/// `kCUPSOptPrinterInfo` (`USE_CUPS`).
pub const CUPS_OPT_PRINTER_INFO: &str = "printer-info";
/// `kCUPSOptPrinterLocation` (`USE_CUPS`).
pub const CUPS_OPT_PRINTER_LOCATION: &str = "printer-location";
/// `kCUPSOptPrinterMakeAndModel` (`USE_CUPS`).
pub const CUPS_OPT_PRINTER_MAKE_AND_MODEL: &str = "printer-make-and-model";
/// `kCUPSOptPrinterType` (`USE_CUPS`).
pub const CUPS_OPT_PRINTER_TYPE: &str = "printer-type";
/// `kCUPSOptPrinterUriSupported` (`USE_CUPS`).
pub const CUPS_OPT_PRINTER_URI_SUPPORTED: &str = "printer-uri-supported";
