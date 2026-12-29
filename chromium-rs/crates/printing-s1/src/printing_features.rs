// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/printing_features.h` and `printing/printing_features.cc`.
//!
//! The Windows features are not ported. The out-of-process printing features
//! are ported as if `ENABLE_OOP_PRINTING` is on, which it is on Linux.

use chromium_base::feature::{Feature, FeatureParam};

/// `features::kAlignPdfDefaultPrintSettingsWithHTML`.
pub const K_ALIGN_PDF_DEFAULT_PRINT_SETTINGS_WITH_HTML: Feature = Feature {
    name: "AlignPdfDefaultPrintSettingsWithHTML",
    enabled_by_default: false,
};

/// `features::kCupsIppPrintingBackend`, Linux only.
pub const K_CUPS_IPP_PRINTING_BACKEND: Feature = Feature {
    name: "CupsIppPrintingBackend",
    enabled_by_default: false,
};

/// `features::kLinuxXdgPrintPortal`, Linux only.
pub const K_LINUX_XDG_PRINT_PORTAL: Feature = Feature {
    name: "LinuxXdgPrintPortal",
    enabled_by_default: true,
};

/// `features::kEnableOopPrintDrivers`. Enabled on Linux and macOS.
pub const K_ENABLE_OOP_PRINT_DRIVERS: Feature = Feature {
    name: "EnableOopPrintDrivers",
    enabled_by_default: true,
};

/// `features::kEnableOopPrintDriversEarlyStart`.
pub const K_ENABLE_OOP_PRINT_DRIVERS_EARLY_START: FeatureParam<bool> = FeatureParam {
    feature: &K_ENABLE_OOP_PRINT_DRIVERS,
    name: "EarlyStart",
    default: false,
};

/// `features::kEnableOopPrintDriversJobPrint`.
pub const K_ENABLE_OOP_PRINT_DRIVERS_JOB_PRINT: FeatureParam<bool> = FeatureParam {
    feature: &K_ENABLE_OOP_PRINT_DRIVERS,
    name: "JobPrint",
    default: true,
};

/// `features::kEnableOopPrintDriversSandbox`.
pub const K_ENABLE_OOP_PRINT_DRIVERS_SANDBOX: FeatureParam<bool> = FeatureParam {
    feature: &K_ENABLE_OOP_PRINT_DRIVERS,
    name: "Sandbox",
    default: false,
};
