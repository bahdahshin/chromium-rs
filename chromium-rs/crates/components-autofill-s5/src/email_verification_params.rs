// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/email_verification_params.h` and
//! `.cc`.

/// `EmailVerificationParams`: the nonce of an email verification and the
/// algorithms that the server accepts for it.
///
/// The C++ default constructor, copy and move operations and destructor are
/// the defaults of Rust (see the derives). The C++ equality operator is
/// `PartialEq`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EmailVerificationParams {
    /// `nonce`. Empty by default.
    pub nonce: String,
    /// `accepted_algs`. `None` by default, which C++ calls `nullopt`.
    pub accepted_algs: Option<Vec<String>>,
}

impl EmailVerificationParams {
    /// `EmailVerificationParams(std::string nonce, std::optional<...> accepted_algs)`.
    pub fn new(nonce: String, accepted_algs: Option<Vec<String>>) -> Self {
        Self {
            nonce,
            accepted_algs,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_empty() {
        let params = EmailVerificationParams::default();
        assert_eq!(params.nonce, "");
        assert_eq!(params.accepted_algs, None);
    }

    #[test]
    fn new_keeps_both_fields() {
        let params =
            EmailVerificationParams::new("nonce".to_string(), Some(vec!["ES256".to_string()]));
        assert_eq!(params.nonce, "nonce");
        assert_eq!(params.accepted_algs, Some(vec!["ES256".to_string()]));
        assert_ne!(params, EmailVerificationParams::default());
    }
}
