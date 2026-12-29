// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/cert_type.h`: the classes of a certificate, used by
//! `CertDatabase` (see `net_cert_s2::cert_database`).

/// `net::CertType`. Its values are the C++ enum values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum CertType {
    #[default]
    Other = 0,
    Ca = 1,
    User = 2,
    Server = 3,
}

/// `NUM_CERT_TYPES`: the number of values of [`CertType`].
pub const NUM_CERT_TYPES: i32 = 4;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_cpp_enum() {
        assert_eq!(0, CertType::Other as i32);
        assert_eq!(1, CertType::Ca as i32);
        assert_eq!(2, CertType::User as i32);
        assert_eq!(3, CertType::Server as i32);
        assert_eq!(NUM_CERT_TYPES, CertType::Server as i32 + 1);
    }
}
