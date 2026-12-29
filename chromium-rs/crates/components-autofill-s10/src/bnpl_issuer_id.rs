// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The `IssuerId` enum of `BnplIssuer`, from
//! `components/autofill/core/browser/data_model/payments/bnpl_issuer.h`. The
//! rest of `bnpl_issuer.h` is not ported in this crate.

/// `BnplIssuer::IssuerId`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IssuerId {
    BnplAffirm = 0,
    BnplZip = 1,
    BnplAfterpay = 2,
    BnplKlarna = 3,
}

/// `BnplIssuer::IssuerId::kMaxValue`.
pub const MAX_VALUE: IssuerId = IssuerId::BnplKlarna;
