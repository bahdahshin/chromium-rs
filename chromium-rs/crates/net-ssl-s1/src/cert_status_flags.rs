// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the `CertStatus` type of `net/cert/cert_status_flags.h`. The
//! header has no crate yet. Only the type is here, since the files of this
//! crate use nothing else from it.

/// A bitwise OR of the certificate status flags. The C++ type is `uint32_t`.
pub type CertStatus = u32;
