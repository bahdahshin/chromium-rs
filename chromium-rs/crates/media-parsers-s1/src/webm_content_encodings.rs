// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/webm/webm_content_encodings.{h,cc}`: the
//! ContentEncoding element of a WebM track.

/// `ContentEncoding::kOrderInvalid`.
pub const ORDER_INVALID: i64 = -1;

/// `ContentEncoding::Scope`. The values follow the ContentEncoding element of
/// the Matroska spec.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum Scope {
    #[default]
    Invalid = 0,
    AllFrameContents = 1,
    TrackPrivateData = 2,
    NextContentEncodingData = 4,
    Max = 7,
}

/// `ContentEncoding::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum Type {
    #[default]
    Invalid = -1,
    Compression = 0,
    Encryption = 1,
}

/// `ContentEncoding::EncryptionAlgo`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum EncryptionAlgo {
    #[default]
    Invalid = -1,
    NotEncrypted = 0,
    Des = 1,
    TripleDes = 2,
    Twofish = 3,
    Blowfish = 4,
    Aes = 5,
}

/// `ContentEncoding::CipherMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum CipherMode {
    #[default]
    Invalid = 0,
    Ctr = 1,
}

/// `ContentEncoding`: one ContentEncoding element of a track.
///
/// The enum fields hold only the values of their enums. The C++ code casts
/// any `int` to the enum, which the Rust code does not do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentEncoding {
    order: i64,
    scope: Scope,
    encoding_type: Type,
    encryption_algo: EncryptionAlgo,
    encryption_key_id: Vec<u8>,
    cipher_mode: CipherMode,
}

impl Default for ContentEncoding {
    /// The C++ constructor. Every field starts at its invalid value, and the
    /// key ID is empty.
    fn default() -> Self {
        Self {
            order: ORDER_INVALID,
            scope: Scope::Invalid,
            encoding_type: Type::Invalid,
            encryption_algo: EncryptionAlgo::Invalid,
            encryption_key_id: Vec::new(),
            cipher_mode: CipherMode::Invalid,
        }
    }
}

impl ContentEncoding {
    /// The order of this encoding among the encodings of its track.
    pub fn order(&self) -> i64 {
        self.order
    }

    pub fn set_order(&mut self, order: i64) {
        self.order = order;
    }

    pub fn scope(&self) -> Scope {
        self.scope
    }

    pub fn set_scope(&mut self, scope: Scope) {
        self.scope = scope;
    }

    pub fn encoding_type(&self) -> Type {
        self.encoding_type
    }

    pub fn set_type(&mut self, encoding_type: Type) {
        self.encoding_type = encoding_type;
    }

    pub fn encryption_algo(&self) -> EncryptionAlgo {
        self.encryption_algo
    }

    pub fn set_encryption_algo(&mut self, encryption_algo: EncryptionAlgo) {
        self.encryption_algo = encryption_algo;
    }

    /// The key ID. It is a byte string, so it is not checked to be UTF-8.
    pub fn encryption_key_id(&self) -> &[u8] {
        &self.encryption_key_id
    }

    /// Sets the key ID.
    ///
    /// The C++ `DCHECK`s that the key ID is not empty. This is a debug
    /// assertion here.
    pub fn set_encryption_key_id(&mut self, encryption_key_id: &[u8]) {
        debug_assert!(!encryption_key_id.is_empty());
        self.encryption_key_id = encryption_key_id.to_vec();
    }

    pub fn cipher_mode(&self) -> CipherMode {
        self.cipher_mode
    }

    pub fn set_cipher_mode(&mut self, mode: CipherMode) {
        self.cipher_mode = mode;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_values_are_invalid() {
        let encoding = ContentEncoding::default();
        assert_eq!(encoding.order(), -1);
        assert_eq!(encoding.scope(), Scope::Invalid);
        assert_eq!(encoding.encoding_type(), Type::Invalid);
        assert_eq!(encoding.encryption_algo(), EncryptionAlgo::Invalid);
        assert_eq!(encoding.cipher_mode(), CipherMode::Invalid);
        assert!(encoding.encryption_key_id().is_empty());
    }

    #[test]
    fn setters_store_values() {
        let mut encoding = ContentEncoding::default();
        encoding.set_order(3);
        encoding.set_scope(Scope::AllFrameContents);
        encoding.set_type(Type::Encryption);
        encoding.set_encryption_algo(EncryptionAlgo::Aes);
        encoding.set_cipher_mode(CipherMode::Ctr);
        encoding.set_encryption_key_id(&[0x01, 0xff, 0x00]);

        assert_eq!(encoding.order(), 3);
        assert_eq!(encoding.scope(), Scope::AllFrameContents);
        assert_eq!(encoding.encoding_type(), Type::Encryption);
        assert_eq!(encoding.encryption_algo(), EncryptionAlgo::Aes);
        assert_eq!(encoding.cipher_mode(), CipherMode::Ctr);
        assert_eq!(encoding.encryption_key_id(), &[0x01, 0xff, 0x00]);
    }

    #[test]
    fn enum_values_match_the_spec() {
        assert_eq!(Scope::Max as i32, 7);
        assert_eq!(Scope::NextContentEncodingData as i32, 4);
        assert_eq!(Type::Invalid as i32, -1);
        assert_eq!(EncryptionAlgo::Aes as i32, 5);
        assert_eq!(CipherMode::Ctr as i32, 1);
    }
}
