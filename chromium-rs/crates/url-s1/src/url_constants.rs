// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Constants from `url/url_constants.h`.
//!
//! The narrow (UTF-8) constants are the ones of the `url-4` crate, which are
//! `&str` values, and they are re-exported here. The UTF-16 constants, named
//! with a `16` suffix in C++, are written here as `&[u16]`.

pub use url_4::url_constants::*;

/// `kAboutBlankURL16` in `url_constants.h`.
pub const ABOUT_BLANK_URL16: &[u16] = &[97, 98, 111, 117, 116, 58, 98, 108, 97, 110, 107];

/// `kAboutSrcdocURL16` in `url_constants.h`.
pub const ABOUT_SRCDOC_URL16: &[u16] = &[97, 98, 111, 117, 116, 58, 115, 114, 99, 100, 111, 99];

/// `kAboutBlankPath16` in `url_constants.h`.
pub const ABOUT_BLANK_PATH16: &[u16] = &[98, 108, 97, 110, 107];

/// `kAboutSrcdocPath16` in `url_constants.h`.
pub const ABOUT_SRCDOC_PATH16: &[u16] = &[115, 114, 99, 100, 111, 99];

/// `kAboutScheme16` in `url_constants.h`.
pub const ABOUT_SCHEME16: &[u16] = &[97, 98, 111, 117, 116];

/// `kBlobScheme16` in `url_constants.h`.
pub const BLOB_SCHEME16: &[u16] = &[98, 108, 111, 98];

/// `kContentScheme16` in `url_constants.h`.
pub const CONTENT_SCHEME16: &[u16] = &[99, 111, 110, 116, 101, 110, 116];

/// `kContentIDScheme16` in `url_constants.h`.
pub const CONTENT_ID_SCHEME16: &[u16] = &[99, 105, 100];

/// `kDataScheme16` in `url_constants.h`.
pub const DATA_SCHEME16: &[u16] = &[100, 97, 116, 97];

/// `kFileScheme16` in `url_constants.h`.
pub const FILE_SCHEME16: &[u16] = &[102, 105, 108, 101];

/// `kFileSystemScheme16` in `url_constants.h`.
pub const FILE_SYSTEM_SCHEME16: &[u16] = &[102, 105, 108, 101, 115, 121, 115, 116, 101, 109];

/// `kFtpScheme16` in `url_constants.h`.
pub const FTP_SCHEME16: &[u16] = &[102, 116, 112];

/// `kHttpScheme16` in `url_constants.h`.
pub const HTTP_SCHEME16: &[u16] = &[104, 116, 116, 112];

/// `kHttpsScheme16` in `url_constants.h`.
pub const HTTPS_SCHEME16: &[u16] = &[104, 116, 116, 112, 115];

/// `kJavaScriptScheme16` in `url_constants.h`.
pub const JAVA_SCRIPT_SCHEME16: &[u16] = &[106, 97, 118, 97, 115, 99, 114, 105, 112, 116];

/// `kMailToScheme16` in `url_constants.h`.
pub const MAIL_TO_SCHEME16: &[u16] = &[109, 97, 105, 108, 116, 111];

/// `kTelScheme16` in `url_constants.h`.
pub const TEL_SCHEME16: &[u16] = &[116, 101, 108];

/// `kUrnScheme16` in `url_constants.h`.
pub const URN_SCHEME16: &[u16] = &[117, 114, 110];

/// `kUuidInPackageScheme16` in `url_constants.h`.
pub const UUID_IN_PACKAGE_SCHEME16: &[u16] = &[
    117, 117, 105, 100, 45, 105, 110, 45, 112, 97, 99, 107, 97, 103, 101,
];

/// `kWebcalScheme16` in `url_constants.h`.
pub const WEBCAL_SCHEME16: &[u16] = &[119, 101, 98, 99, 97, 108];

/// `kWsScheme16` in `url_constants.h`.
pub const WS_SCHEME16: &[u16] = &[119, 115];

/// `kWssScheme16` in `url_constants.h`.
pub const WSS_SCHEME16: &[u16] = &[119, 115, 115];

/// `kStandardSchemeSeparator16` in `url_constants.h`.
pub const STANDARD_SCHEME_SEPARATOR16: &[u16] = &[58, 47, 47];
