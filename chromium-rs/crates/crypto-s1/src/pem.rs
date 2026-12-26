// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Reading PEM files. The PEM decoder is BoringSSL's and is supplied by the
//! caller.

use std::path::Path;

/// `bssl::PEMToken`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PemToken {
    /// The type after `BEGIN`, such as `CERTIFICATE`.
    pub name: String,
    /// The decoded body.
    pub data: Vec<u8>,
}

/// The PEM decoder, `bssl::PEMDecode` and `bssl::PEMDecodeSingle`.
pub trait PemDecoder {
    /// Returns every block whose type is in `allowed_types`.
    fn decode(&self, text: &[u8], allowed_types: &[&str]) -> Vec<PemToken>;
    /// Returns the body of the one block of type `allowed_type`, or `None` if
    /// there is not exactly one.
    fn decode_single(&self, text: &[u8], allowed_type: &str) -> Option<Vec<u8>>;
}

/// `crypto::pem::MessagesFromFile`. Returns no messages if the file cannot be
/// read.
#[must_use]
pub fn messages_from_file(
    decoder: &dyn PemDecoder,
    path: &Path,
    allowed_types: &[&str],
) -> Vec<PemToken> {
    let Ok(contents) = std::fs::read(path) else {
        return Vec::new();
    };
    decoder.decode(&contents, allowed_types)
}

/// `crypto::pem::SingleMessageFromFile`.
#[must_use]
pub fn single_message_from_file(
    decoder: &dyn PemDecoder,
    path: &Path,
    allowed_type: &str,
) -> Option<Vec<u8>> {
    let contents = std::fs::read(path).ok()?;
    decoder.decode_single(&contents, allowed_type)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A decoder that finds no blocks. A missing file must not reach it.
    struct NoBlocks;

    impl PemDecoder for NoBlocks {
        fn decode(&self, _text: &[u8], _allowed_types: &[&str]) -> Vec<PemToken> {
            panic!("the decoder must not run for a missing file");
        }

        fn decode_single(&self, _text: &[u8], _allowed_type: &str) -> Option<Vec<u8>> {
            panic!("the decoder must not run for a missing file");
        }
    }

    /// `PemTest.MissingFile`: a file that does not exist gives no messages.
    #[test]
    fn missing_file() {
        let path = Path::new("does-not-exist-crypto-s1-pem-test.pem");
        assert!(!path.exists());
        assert_eq!(messages_from_file(&NoBlocks, path, &["BLOCK"]), Vec::new());
        assert_eq!(single_message_from_file(&NoBlocks, path, "BLOCK"), None);
    }
}
