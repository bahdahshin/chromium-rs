// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/private_verification_tokens/common/private_verification_tokens_token.h`
//! and `.cc`.

use chromium_base::time::{Clock, Time, TimeDelta};
use url_s3::origin::Origin;

/// `private_verification_tokens::SerializedToken`.
pub type SerializedToken = Vec<u8>;

/// `private_verification_tokens::PrivateVerificationTokensToken`: one token of
/// an issuer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrivateVerificationTokensToken {
    issuer: Origin,
    token: SerializedToken,
    key_id: u32,
    expiration: Time,
    version: u32,
    creation_time: Time,
    is_proxied: bool,
}

impl PrivateVerificationTokensToken {
    /// Creates a token. The creation time is cut to whole seconds, as in C++.
    ///
    /// # Panics
    ///
    /// If `issuer` is opaque. The C++ constructor has `CHECK(!issuer_.opaque())`.
    pub fn new(
        issuer: Origin,
        token: SerializedToken,
        key_id: u32,
        expiration: Time,
        version: u32,
        creation_time: Time,
        is_proxied: bool,
    ) -> Self {
        assert!(!issuer.opaque());
        // `base::Time::UnixEpoch() + base::Seconds((creation_time - UnixEpoch).InSeconds())`.
        // `in_secs` truncates toward zero, as `InSeconds` does.
        let whole_seconds = (creation_time - Time::UNIX_EPOCH).in_secs();
        Self {
            issuer,
            token,
            key_id,
            expiration,
            version,
            creation_time: Time::UNIX_EPOCH + TimeDelta::from_secs(whole_seconds),
            is_proxied,
        }
    }

    /// Creates a token whose creation time is the current time of `clock`.
    /// The C++ default argument is `base::Time::Now()`.
    ///
    /// # Panics
    ///
    /// If `issuer` is opaque.
    pub fn new_created_now(
        clock: &dyn Clock,
        issuer: Origin,
        token: SerializedToken,
        key_id: u32,
        expiration: Time,
        version: u32,
        is_proxied: bool,
    ) -> Self {
        Self::new(
            issuer,
            token,
            key_id,
            expiration,
            version,
            clock.now(),
            is_proxied,
        )
    }

    /// The issuer origin this token is for.
    pub fn issuer(&self) -> &Origin {
        &self.issuer
    }

    /// The serialized token: `Token` of draft-yun-cfrg-athm, that is
    /// `t_enc[Ns]`, `P_enc[Ne]` and `Q_enc[Ne]`.
    pub fn token(&self) -> &[u8] {
        &self.token
    }

    /// The id of the public key that was used. It lets the issuer find the key.
    pub fn key_id(&self) -> u32 {
        self.key_id
    }

    /// The token should not be used past this time.
    pub fn expiration(&self) -> Time {
        self.expiration
    }

    /// The protocol version. It decides the ATHM parameters, and how group
    /// elements are serialized.
    pub fn version(&self) -> u32 {
        self.version
    }

    pub fn creation_time(&self) -> Time {
        self.creation_time
    }

    /// Whether this token was obtained through the proxy server.
    pub fn is_proxied(&self) -> bool {
        self.is_proxied
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::time::{TestClock, TimeDelta};
    use url_parse_s1::{gurl, Url};

    use super::*;

    #[test]
    fn create() {
        let issuer = Origin::create(&Url::default(), &gurl("https://a.example"));
        let serialized_token: SerializedToken = vec![3, 5, 7, 42];
        let key_id: u32 = 7;
        let expiration = Time::UNIX_EPOCH + TimeDelta::from_millis(27);
        let version: u32 = 3;
        let token = PrivateVerificationTokensToken::new(
            issuer.clone(),
            serialized_token.clone(),
            key_id,
            expiration,
            version,
            Time::UNIX_EPOCH,
            false,
        );
        assert_eq!(*token.issuer(), issuer);
        assert_eq!(token.token(), serialized_token.as_slice());
        assert_eq!(token.key_id(), key_id);
        assert_eq!(token.expiration(), expiration);
        assert_eq!(token.version(), version);
        assert!(!token.is_proxied());

        let creation_time = Time::UNIX_EPOCH + TimeDelta::from_secs(100);
        let unproxied_token = PrivateVerificationTokensToken::new(
            issuer.clone(),
            serialized_token.clone(),
            key_id,
            expiration,
            version,
            creation_time,
            false,
        );
        let proxied_token = PrivateVerificationTokensToken::new(
            issuer,
            serialized_token,
            key_id,
            expiration,
            version,
            creation_time,
            true,
        );
        assert!(!unproxied_token.is_proxied());
        assert!(proxied_token.is_proxied());
        assert_ne!(unproxied_token, proxied_token);
    }

    #[test]
    fn new_created_now_takes_the_time_of_the_clock() {
        let issuer = Origin::create(&Url::default(), &gurl("https://a.example"));
        let clock = TestClock::default();
        clock.advance(TimeDelta::from_millis(1_500));
        let token = PrivateVerificationTokensToken::new_created_now(
            &clock,
            issuer,
            Vec::new(),
            1,
            Time::UNIX_EPOCH,
            1,
            true,
        );
        // The clock starts at one day past the epoch. The creation time is cut
        // to whole seconds: 86401.5 s becomes 86401 s.
        assert_eq!(
            token.creation_time(),
            Time::UNIX_EPOCH + TimeDelta::from_secs(86_401)
        );
        assert!(token.is_proxied());
    }

    #[test]
    fn creation_time_is_cut_to_whole_seconds() {
        let issuer = Origin::create(&Url::default(), &gurl("https://a.example"));
        let creation_time = Time::UNIX_EPOCH + TimeDelta::from_millis(100_999);
        let token = PrivateVerificationTokensToken::new(
            issuer,
            Vec::new(),
            1,
            Time::UNIX_EPOCH,
            1,
            creation_time,
            false,
        );
        assert_eq!(
            token.creation_time(),
            Time::UNIX_EPOCH + TimeDelta::from_secs(100)
        );
    }

    #[test]
    #[should_panic]
    fn opaque_issuer_panics() {
        let _ = PrivateVerificationTokensToken::new(
            Origin::new(),
            Vec::new(),
            1,
            Time::UNIX_EPOCH,
            1,
            Time::UNIX_EPOCH,
            false,
        );
    }
}
