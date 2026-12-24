// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The `RecordRdata` base interface, from `net/dns/record_rdata.h`.
//!
//! Only the interface is here. The other RData types in that header (A, AAAA,
//! CNAME, PTR, SRV, TXT, NSEC) are not part of this crate's slice. A caller
//! supplies them through [`crate::record_parsed::RdataFactory`].

use std::any::Any;

/// Parsed representation of the extra data in a record. Does not include the
/// standard DNS record fields (name, type, class and TTL).
pub trait RecordRdata {
    /// Returns true if `other` has the same data. The C++ code compares the
    /// data with the same type; a different type always gives false.
    fn is_equal(&self, other: &dyn RecordRdata) -> bool;

    /// The DNS record type of this data.
    fn rtype(&self) -> u16;

    /// Used to get the concrete type back, in place of C++ `static_cast`.
    fn as_any(&self) -> &dyn Any;
}

/// A [`RecordRdata`] type that has a fixed record type, `kType` in C++.
pub trait KnownRecordRdata: RecordRdata + 'static {
    /// The record type that this data is for.
    const TYPE: u16;
}
