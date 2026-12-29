// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/web_package/signed_web_bundles/integrity_block_attributes.h`
//! and `.cc`.

/// `web_package::IntegrityBlockAttributes`: the web bundle id and the CBOR
/// bytes of an integrity block.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct IntegrityBlockAttributes {
    web_bundle_id: Vec<u8>,
    cbor: Vec<u8>,
}

impl IntegrityBlockAttributes {
    /// `IntegrityBlockAttributes(std::string web_bundle_id, std::vector<uint8_t> cbor)`.
    pub fn new(web_bundle_id: Vec<u8>, cbor: Vec<u8>) -> Self {
        Self {
            web_bundle_id,
            cbor,
        }
    }

    /// `web_bundle_id()`.
    pub fn web_bundle_id(&self) -> &[u8] {
        &self.web_bundle_id
    }

    /// `cbor()`.
    pub fn cbor(&self) -> &[u8] {
        &self.cbor
    }
}

#[cfg(test)]
mod tests {
    use super::IntegrityBlockAttributes;

    #[test]
    fn keeps_the_bundle_id_and_the_cbor() {
        let attributes = IntegrityBlockAttributes::new(b"bundle".to_vec(), vec![1, 2, 3]);
        assert_eq!(attributes.web_bundle_id(), b"bundle");
        assert_eq!(attributes.cbor(), &[1, 2, 3]);
        assert_eq!(IntegrityBlockAttributes::default().cbor(), &[] as &[u8]);
    }
}
