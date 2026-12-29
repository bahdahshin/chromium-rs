// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/backend/cups_ipp_constants.h` and `.cc`.
//!
//! The four `CUPS_*` macros of the C++ are the strings that CUPS defines
//! (`copies`, `media`, `print-color-mode` and `sides`). The CUPS header is not
//! in the source tree, so these values are not compared with it.
//!
//! The ChromeOS-only names are here, as ChromeOS is a platform this port covers.

/// `printing::kIppDocumentFormat`.
pub const K_IPP_DOCUMENT_FORMAT: &str = "document-format";
/// `printing::kIppDocumentName`.
pub const K_IPP_DOCUMENT_NAME: &str = "document-name";
/// `printing::kIppJobId`.
pub const K_IPP_JOB_ID: &str = "job-id";
/// `printing::kIppJobName`.
pub const K_IPP_JOB_NAME: &str = "job-name";
/// `printing::kIppLastDocument`.
pub const K_IPP_LAST_DOCUMENT: &str = "last-document";
/// `printing::kIppPin`.
pub const K_IPP_PIN: &str = "job-password";
/// `printing::kIppPinEncryption`.
pub const K_IPP_PIN_ENCRYPTION: &str = "job-password-encryption";
/// `printing::kIppPrinterUri`.
pub const K_IPP_PRINTER_URI: &str = "printer-uri";
/// `printing::kIppRequestedAttributes`.
pub const K_IPP_REQUESTED_ATTRIBUTES: &str = "requested-attributes";
/// `printing::kIppRequestingUserName`.
pub const K_IPP_REQUESTING_USER_NAME: &str = "requesting-user-name";
/// `printing::kIppMediaColDatabase`.
pub const K_IPP_MEDIA_COL_DATABASE: &str = "media-col-database";
/// `printing::kIppCollate`.
pub const K_IPP_COLLATE: &str = "multiple-document-handling";
/// `printing::kIppCopies`, which is `CUPS_COPIES`.
pub const K_IPP_COPIES: &str = "copies";
/// `printing::kIppColor`, which is `CUPS_PRINT_COLOR_MODE`.
pub const K_IPP_COLOR: &str = "print-color-mode";
/// `printing::kIppMedia`, which is `CUPS_MEDIA`.
pub const K_IPP_MEDIA: &str = "media";
/// `printing::kIppMediaCol`.
pub const K_IPP_MEDIA_COL: &str = "media-col";
/// `printing::kIppDuplex`, which is `CUPS_SIDES`.
pub const K_IPP_DUPLEX: &str = "sides";
/// `printing::kIppResolution`.
pub const K_IPP_RESOLUTION: &str = "printer-resolution";
/// `printing::kIppPrintQuality`.
pub const K_IPP_PRINT_QUALITY: &str = "print-quality";
/// `printing::kCollated`.
pub const K_COLLATED: &str = "separate-documents-collated-copies";
/// `printing::kUncollated`.
pub const K_UNCOLLATED: &str = "separate-documents-uncollated-copies";
/// `printing::kIppMediaBottomMargin`.
pub const K_IPP_MEDIA_BOTTOM_MARGIN: &str = "media-bottom-margin";
/// `printing::kIppMediaLeftMargin`.
pub const K_IPP_MEDIA_LEFT_MARGIN: &str = "media-left-margin";
/// `printing::kIppMediaRightMargin`.
pub const K_IPP_MEDIA_RIGHT_MARGIN: &str = "media-right-margin";
/// `printing::kIppMediaSize`.
pub const K_IPP_MEDIA_SIZE: &str = "media-size";
/// `printing::kIppMediaSource`.
pub const K_IPP_MEDIA_SOURCE: &str = "media-source";
/// `printing::kIppMediaTopMargin`.
pub const K_IPP_MEDIA_TOP_MARGIN: &str = "media-top-margin";
/// `printing::kIppMediaType`.
pub const K_IPP_MEDIA_TYPE: &str = "media-type";
/// `printing::kIppXDimension`.
pub const K_IPP_X_DIMENSION: &str = "x-dimension";
/// `printing::kIppYDimension`.
pub const K_IPP_Y_DIMENSION: &str = "y-dimension";

/// `printing::kIppDocumentAttributes` (ChromeOS).
pub const K_IPP_DOCUMENT_ATTRIBUTES: &str = "document-creation-attributes";
/// `printing::kIppJobAttributes` (ChromeOS).
pub const K_IPP_JOB_ATTRIBUTES: &str = "job-creation-attributes";
/// `printing::kPinEncryptionNone` (ChromeOS).
pub const K_PIN_ENCRYPTION_NONE: &str = "none";
/// `printing::kOptionFalse` (ChromeOS).
pub const K_OPTION_FALSE: &str = "false";
/// `printing::kOptionTrue` (ChromeOS).
pub const K_OPTION_TRUE: &str = "true";
/// `printing::kIppClientInfo` (ChromeOS).
pub const K_IPP_CLIENT_INFO: &str = "client-info";
/// `printing::kIppClientName` (ChromeOS).
pub const K_IPP_CLIENT_NAME: &str = "client-name";
/// `printing::kIppClientPatches` (ChromeOS).
pub const K_IPP_CLIENT_PATCHES: &str = "client-patches";
/// `printing::kIppClientStringVersion` (ChromeOS).
pub const K_IPP_CLIENT_STRING_VERSION: &str = "client-string-version";
/// `printing::kIppClientType` (ChromeOS).
pub const K_IPP_CLIENT_TYPE: &str = "client-type";
/// `printing::kIppClientVersion` (ChromeOS).
pub const K_IPP_CLIENT_VERSION: &str = "client-version";
/// `printing::kIppPrintScaling` (ChromeOS).
pub const K_IPP_PRINT_SCALING: &str = "print-scaling";
