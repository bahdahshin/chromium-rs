// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/print_job_constants_cups.h` and
//! `printing/print_job_constants_cups.cc`.
//!
//! The option names and values of CUPS PPD files. `PpdColorSetting` and
//! `GetKnownPpdColorSettings` are only compiled on macOS, so they are not
//! ported here.

pub const K_CUPS_COLOR_MODE: &str = "ColorMode";
pub const K_CUPS_COLOR_MODEL: &str = "ColorModel";
pub const K_CUPS_PRINTOUT_MODE: &str = "PrintoutMode";
pub const K_CUPS_PROCESS_COLOR_MODEL: &str = "ProcessColorModel";
pub const K_CUPS_BROTHER_MONO_COLOR: &str = "BRMonoColor";
pub const K_CUPS_BROTHER_PRINT_QUALITY: &str = "BRPrintQuality";
pub const K_CUPS_CANON_CN_COLOR_MODE: &str = "CNColorMode";
pub const K_CUPS_CANON_CNIJ_GRAY_SCALE: &str = "CNIJGrayScale";
pub const K_CUPS_EPSON_EPIJ_INK: &str = "EPIJ_Ink_";
pub const K_CUPS_EPSON_INK: &str = "Ink";
pub const K_CUPS_HP_COLOR_MODE: &str = "HPColorMode";
pub const K_CUPS_HP_PJL_COLOR_AS_GRAY: &str = "HPPJLColorAsGray";
pub const K_CUPS_KONICA_MINOLTA_SELECT_COLOR: &str = "SelectColor";
pub const K_CUPS_LEXMARK_BLW: &str = "BLW";
pub const K_CUPS_OKI_CONTROL: &str = "OKControl";
pub const K_CUPS_SHARP_ARC_MODE: &str = "ARCMode";
pub const K_CUPS_XEROX_XR_OUTPUT_COLOR: &str = "XROutputColor";
pub const K_CUPS_XEROX_XRX_COLOR: &str = "XRXColor";
pub const K_AUTO: &str = "Auto";
pub const K_BLACK: &str = "Black";
pub const K_CMYK: &str = "CMYK";
pub const K_KCMY: &str = "KCMY";
pub const K_CMY_K: &str = "CMY+K";
pub const K_CMY: &str = "CMY";
pub const K_COLOR: &str = "Color";
pub const K_DRAFT_GRAY: &str = "Draft.Gray";
pub const K_EPSON_COLOR: &str = "COLOR";
pub const K_EPSON_MONO: &str = "MONO";
pub const K_FULL_COLOR: &str = "FullColor";
pub const K_GRAY: &str = "Gray";
pub const K_GRAYSCALE: &str = "Grayscale";
pub const K_GREYSCALE: &str = "Greyscale";
pub const K_HIGH_GRAY: &str = "High.Gray";
pub const K_HP_COLOR_PRINT: &str = "ColorPrint";
pub const K_HP_GRAYSCALE_PRINT: &str = "GrayscalePrint";
pub const K_HP_PJL_COLOR_AS_GRAY_NO: &str = "no";
pub const K_HP_PJL_COLOR_AS_GRAY_YES: &str = "yes";
pub const K_LEXMARK_BLW_FALSE: &str = "FalseM";
pub const K_LEXMARK_BLW_TRUE: &str = "TrueM";
pub const K_MONO: &str = "Mono";
pub const K_MONOCHROME: &str = "Monochrome";
pub const K_NORMAL: &str = "Normal";
pub const K_NORMAL_GRAY: &str = "Normal.Gray";
pub const K_ONE: &str = "1";
pub const K_PRINT_AS_COLOR: &str = "PrintAsColor";
pub const K_PRINT_AS_GRAYSCALE: &str = "PrintAsGrayscale";
pub const K_RGB: &str = "RGB";
pub const K_RGBA: &str = "RGBA";
pub const K_RGB16: &str = "RGB16";
pub const K_SAMSUNG_COLOR_FALSE: &str = "False";
pub const K_SAMSUNG_COLOR_TRUE: &str = "True";
pub const K_SHARP_CM_COLOR: &str = "CMColor";
pub const K_SHARP_CMBW: &str = "CMBW";
pub const K_XEROX_AUTOMATIC: &str = "Automatic";
pub const K_XEROX_BW: &str = "BW";
pub const K_ZERO: &str = "0";
