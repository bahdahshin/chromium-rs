// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/login/auth/public/challenge_response_key.h`
//! and `.cc`.

/// `ChallengeResponseKey::SignatureAlgorithm`: the cryptographic signature
/// algorithms for challenge requests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SignatureAlgorithm {
    /// `kRsassaPkcs1V15Sha1`.
    RsassaPkcs1V15Sha1,
    /// `kRsassaPkcs1V15Sha256`.
    RsassaPkcs1V15Sha256,
    /// `kRsassaPkcs1V15Sha384`.
    RsassaPkcs1V15Sha384,
    /// `kRsassaPkcs1V15Sha512`.
    RsassaPkcs1V15Sha512,
}

/// `ash::ChallengeResponseKey`: a challenge-response key for user
/// authentication.
///
/// The C++ getters and setters are public fields here.
#[derive(Clone, Debug, Default)]
pub struct ChallengeResponseKey {
    /// The DER-encoded X.509 Subject Public Key Info. It is binary, so it is
    /// bytes and not a string.
    pub public_key_spki_der: Vec<u8>,
    /// The supported signature algorithms, most preferred first. Empty means
    /// that the key cannot be used for signing.
    pub signature_algorithms: Vec<SignatureAlgorithm>,
    /// The id of the extension that signs with the key.
    pub extension_id: String,
}

/// `operator==`: compares the public key and the algorithms. The extension id
/// is not compared, as in C++. `!=` is the negation of this.
impl PartialEq for ChallengeResponseKey {
    fn eq(&self, other: &Self) -> bool {
        self.public_key_spki_der == other.public_key_spki_der
            && self.signature_algorithms == other.signature_algorithms
    }
}

/// `ash::DeserializedChallengeResponseKey`: the parts of a
/// [`ChallengeResponseKey`] that are persisted to disk.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeserializedChallengeResponseKey {
    /// The DER-encoded Subject Public Key Info.
    pub public_key_spki_der: Vec<u8>,
    /// The id of the extension.
    pub extension_id: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equality_ignores_extension_id() {
        let a = ChallengeResponseKey {
            public_key_spki_der: vec![1, 2, 3],
            signature_algorithms: vec![SignatureAlgorithm::RsassaPkcs1V15Sha256],
            ..Default::default()
        };
        let mut b = a.clone();
        b.extension_id = "ext".to_string();
        assert!(a == b);
        assert!(!(a != b));
        b.signature_algorithms
            .push(SignatureAlgorithm::RsassaPkcs1V15Sha1);
        assert!(a != b);
    }
}
