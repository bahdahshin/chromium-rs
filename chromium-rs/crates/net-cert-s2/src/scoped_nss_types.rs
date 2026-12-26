// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/scoped_nss_types.h`.
//!
//! The C++ types own a `CERTCertificate` of NSS, and free it with
//! `CERT_DestroyCertificate`. NSS is not used in this crate. [`NssCertificate`]
//! is the owner that the caller supplies. Its `Drop` does the work of the C++
//! deleter `FreeCERTCertificate`.

/// An NSS certificate that is released when it is dropped.
pub trait NssCertificate: Send {}

/// `ScopedCERTCertificate`: an owned NSS certificate.
pub type ScopedCertCertificate = Box<dyn NssCertificate>;

/// `ScopedCERTCertificateList`.
pub type ScopedCertCertificateList = Vec<ScopedCertCertificate>;
