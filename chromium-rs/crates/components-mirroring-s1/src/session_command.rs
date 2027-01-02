// Copyright 2006 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sessions/core/session_command.{h,cc}`.
//!
//! A command is an id and a chunk of bytes. `Serialize` writes it as a size
//! field, the id and the contents, either in clear or encrypted with an
//! [`Encryptor`]. VLOG messages are not ported.

use std::cmp::min;

use chromium_base::pickle::{Pickle, PickleIterator};
use components_services_s1::os_crypt_async::common::encryptor::Encryptor;

/// `SessionCommand::id_type`.
pub type IdType = u8;

/// `SessionCommand::size_type`.
pub type SizeType = u16;

/// The size field of an encrypted command. It is a `u32` because the encrypted
/// contents can be larger than `MAX_CONTENT_SIZE`.
type EncryptedSizeType = u32;

/// `sizeof(id_type)`.
const SIZE_OF_ID: usize = size_of::<IdType>();
/// `sizeof(size_type)`.
const SIZE_OF_SIZE_FIELD: usize = size_of::<SizeType>();
/// `sizeof(encrypted_size_type)`.
const SIZE_OF_ENCRYPTED_SIZE_FIELD: usize = size_of::<EncryptedSizeType>();

/// A value that [`SessionCommand::get_contents_struct`] can copy its bytes
/// into. The C++ `GetContents<T>` copies the object representation of any `T`.
/// Without `unsafe`, this is written for the fixed-size types below, which have
/// no padding. Their bytes are the native-endian bytes of the value.
pub trait PlainData: Sized {
    /// The size of the value in bytes, `sizeof(T)`.
    const SIZE: usize;

    /// Sets the value from `bytes`, which has exactly `SIZE` bytes.
    fn copy_from_bytes(&mut self, bytes: &[u8]);
}

macro_rules! plain_data_int {
    ($($ty:ty),* $(,)?) => {$(
        impl PlainData for $ty {
            const SIZE: usize = std::mem::size_of::<$ty>();

            fn copy_from_bytes(&mut self, bytes: &[u8]) {
                let mut raw = [0u8; std::mem::size_of::<$ty>()];
                raw.copy_from_slice(bytes);
                *self = <$ty>::from_ne_bytes(raw);
            }
        }
    )*};
}

plain_data_int!(u8, i8, u16, i16, u32, i32, u64, i64, f32, f64);

impl<T: PlainData, const N: usize> PlainData for [T; N] {
    const SIZE: usize = T::SIZE * N;

    fn copy_from_bytes(&mut self, bytes: &[u8]) {
        for (item, chunk) in self.iter_mut().zip(bytes.chunks_exact(T::SIZE)) {
            item.copy_from_bytes(chunk);
        }
    }
}

/// `SessionCommand` stores information used for restoring a session. It holds an
/// identifier and an arbitrary chunk of data. The meaning of both is specific to
/// the service that creates the command.
#[derive(Debug, PartialEq, Eq)]
pub struct SessionCommand {
    id: IdType,
    contents: Vec<u8>,
}

impl SessionCommand {
    /// The maximum size of the contents. If it is exceeded, the contents are
    /// truncated in `serialize`.
    pub const MAX_CONTENT_SIZE: usize = (SizeType::MAX as usize) - SIZE_OF_ID;

    /// `SessionCommand(id_type id, size_type size)`: the contents are zeros. The
    /// size may be larger than `MAX_CONTENT_SIZE`, and `serialize` truncates.
    pub fn new(id: IdType, size: SizeType) -> Self {
        Self {
            id,
            contents: vec![0; usize::from(size)],
        }
    }

    /// `SessionCommand(id_type id, const base::Pickle& pickle)`: the contents are
    /// the bytes of the pickle, with its header.
    pub fn from_pickle(id: IdType, pickle: &Pickle) -> Self {
        let contents = pickle.as_bytes();
        debug_assert!(contents.len() < Self::MAX_CONTENT_SIZE);
        Self { id, contents }
    }

    /// An identifier for the command.
    pub fn id(&self) -> IdType {
        self.id
    }

    /// The contents of the command.
    pub fn contents(&self) -> &[u8] {
        &self.contents
    }

    /// The contents of the command, for writing.
    pub fn contents_mut(&mut self) -> &mut [u8] {
        &mut self.contents
    }

    /// `GetContents(base::span<uint8_t> dest)`: copies the contents to `dest`.
    /// Returns false, and copies nothing, if the sizes differ.
    pub fn get_contents(&self, dest: &mut [u8]) -> bool {
        if self.contents.len() != dest.len() {
            return false;
        }
        dest.copy_from_slice(&self.contents);
        true
    }

    /// `GetContents(T& dest)`: copies the contents into `dest`, as the bytes of
    /// the value. Returns false, and changes nothing, if the size of `T` differs
    /// from the size of the contents.
    ///
    /// The C++ template takes any type. Here the type implements [`PlainData`].
    pub fn get_contents_struct<T: PlainData>(&self, dest: &mut T) -> bool {
        if self.contents.len() != T::SIZE {
            return false;
        }
        dest.copy_from_bytes(&self.contents);
        true
    }

    /// `ContentsAsPickle()`: an iterator that reads the contents as a pickle.
    pub fn contents_as_pickle(&self) -> PickleIterator<'_> {
        PickleIterator::with_data(&self.contents)
    }

    /// `Clone()`: a copy with the same id and contents.
    pub fn clone_command(&self) -> Box<SessionCommand> {
        Box::new(SessionCommand {
            id: self.id,
            contents: self.contents.clone(),
        })
    }

    /// The contents that `serialize` writes: at most `MAX_CONTENT_SIZE` bytes.
    fn truncated_contents(&self) -> &[u8] {
        let contents_size = min(self.contents.len(), Self::MAX_CONTENT_SIZE);
        self.contents.get(..contents_size).unwrap_or_default()
    }

    /// `Serialize(Encryptor*)`: with no encryptor the contents are cleartext. On
    /// an error an empty vector is returned.
    pub fn serialize(&self, encryptor: Option<&Encryptor>) -> Vec<u8> {
        match encryptor {
            Some(encryptor) => self.serialize_with_encryption(encryptor),
            None => self.serialize_as_cleartext(),
        }
    }

    fn serialize_as_cleartext(&self) -> Vec<u8> {
        let contents = self.truncated_contents();
        // The size field counts the id and the contents. It fits in a size_type,
        // since the contents are at most MAX_CONTENT_SIZE bytes.
        let size_field_value =
            SizeType::try_from(SIZE_OF_ID + contents.len()).unwrap_or(SizeType::MAX);
        let mut result = Vec::with_capacity(SIZE_OF_SIZE_FIELD + usize::from(size_field_value));
        result.extend_from_slice(&size_field_value.to_ne_bytes());
        result.push(self.id);
        result.extend_from_slice(contents);
        result
    }

    fn serialize_with_encryption(&self, encryptor: &Encryptor) -> Vec<u8> {
        let contents = self.truncated_contents();
        let mut payload = Vec::with_capacity(SIZE_OF_ID + contents.len());
        payload.push(self.id);
        payload.extend_from_slice(contents);

        let Some(encrypted) = encryptor.encrypt_string(&payload) else {
            return Vec::new();
        };
        let Ok(encrypted_size) = EncryptedSizeType::try_from(encrypted.len()) else {
            return Vec::new();
        };

        let mut result = Vec::with_capacity(SIZE_OF_ENCRYPTED_SIZE_FIELD + encrypted.len());
        result.extend_from_slice(&encrypted_size.to_ne_bytes());
        result.extend_from_slice(&encrypted);
        result
    }

    /// `GetSerializedSize(data, encrypted)`: the total size of the command that
    /// starts `data`, if `data` holds its size field. A size field of `data` is
    /// not checked against the rest of `data`.
    pub fn get_serialized_size(data: &[u8], encrypted: bool) -> Option<usize> {
        let sizeof_size_field = if encrypted {
            SIZE_OF_ENCRYPTED_SIZE_FIELD
        } else {
            SIZE_OF_SIZE_FIELD
        };
        // If there is just one byte of data, it is ignored and not an error.
        let size_bytes = data.get(..sizeof_size_field)?;
        let size_field_value = if encrypted {
            usize::try_from(u32::from_ne_bytes(size_bytes.try_into().ok()?)).ok()?
        } else {
            usize::from(u16::from_ne_bytes(size_bytes.try_into().ok()?))
        };
        sizeof_size_field.checked_add(size_field_value)
    }

    /// `Deserialize(data, Encryptor*)`: the command that `serialize` wrote. With no
    /// encryptor the data is cleartext. On an error `None` is returned.
    pub fn deserialize(data: &[u8], encryptor: Option<&Encryptor>) -> Option<Box<SessionCommand>> {
        match encryptor {
            Some(encryptor) => Self::deserialize_encrypted(data, encryptor),
            None => Self::deserialize_cleartext(data),
        }
    }

    fn deserialize_cleartext(data: &[u8]) -> Option<Box<SessionCommand>> {
        let size_bytes = data.get(..SIZE_OF_SIZE_FIELD)?;
        let size_field_value = usize::from(u16::from_ne_bytes(size_bytes.try_into().ok()?));
        let remaining = data.get(SIZE_OF_SIZE_FIELD..)?;
        if remaining.len() < size_field_value {
            return None;
        }
        if size_field_value < SIZE_OF_ID {
            return None;
        }

        let command_id = *remaining.first()?;
        let content_size = size_field_value - SIZE_OF_ID;
        let contents = remaining.get(SIZE_OF_ID..SIZE_OF_ID + content_size)?;
        Some(Box::new(SessionCommand {
            id: command_id,
            contents: contents.to_vec(),
        }))
    }

    fn deserialize_encrypted(data: &[u8], encryptor: &Encryptor) -> Option<Box<SessionCommand>> {
        let size_bytes = data.get(..SIZE_OF_ENCRYPTED_SIZE_FIELD)?;
        let size_field_value =
            usize::try_from(u32::from_ne_bytes(size_bytes.try_into().ok()?)).ok()?;
        let remaining = data.get(SIZE_OF_ENCRYPTED_SIZE_FIELD..)?;
        // The size is checked against the data before anything is allocated.
        let ciphertext = remaining.get(..size_field_value)?;

        let decrypted = encryptor.decrypt_data(ciphertext, None)?;
        let (&command_id, contents) = decrypted.split_first()?;
        // The contents must fit the size_type of a command, as in the C++.
        if contents.len() > usize::from(SizeType::MAX) {
            return None;
        }
        Some(Box::new(SessionCommand {
            id: command_id,
            contents: contents.to_vec(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chromium_base::pickle::Pickle;
    use chromium_mojom::components::os_crypt::r#async::common::algorithm::Algorithm;
    use components_services_s1::os_crypt_async::common::encryptor::{
        Cipher, Encryptor, Key, KeyRing,
    };

    use super::*;

    /// A fake cipher for the tests. It is not secure. Each seal adds a tag that
    /// covers the key, the nonce and the ciphertext, and `open` rejects data whose
    /// tag does not match, as the real AES-GCM does.
    struct FakeCipher;

    const FAKE_TAG_SIZE: usize = 8;

    fn mix(mut x: u64) -> u64 {
        x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^ (x >> 31)
    }

    fn fnv(parts: &[&[u8]]) -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for part in parts {
            for &byte in *part {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
            hash ^= 0xff;
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash
    }

    fn stream_xor(key: &[u8], nonce: &[u8], input: &[u8]) -> Vec<u8> {
        let seed = fnv(&[key, nonce]);
        input
            .iter()
            .enumerate()
            .map(|(i, &byte)| {
                let k = mix(seed ^ (i as u64)).to_le_bytes()[0];
                byte ^ k
            })
            .collect()
    }

    fn tag(key: &[u8], nonce: &[u8], ciphertext: &[u8]) -> [u8; FAKE_TAG_SIZE] {
        fnv(&[key, nonce, ciphertext]).to_le_bytes()
    }

    fn seal(key: &[u8], nonce: &[u8], plaintext: &[u8]) -> Vec<u8> {
        let ciphertext = stream_xor(key, nonce, plaintext);
        let mut out = tag(key, nonce, &ciphertext).to_vec();
        out.splice(0..0, ciphertext);
        out
    }

    fn open(key: &[u8], nonce: &[u8], data: &[u8]) -> Option<Vec<u8>> {
        let split = data.len().checked_sub(FAKE_TAG_SIZE)?;
        let (ciphertext, found_tag) = data.split_at(split);
        if tag(key, nonce, ciphertext).as_slice() != found_tag {
            return None;
        }
        Some(stream_xor(key, nonce, ciphertext))
    }

    impl Cipher for FakeCipher {
        fn aes_256_gcm_seal(&self, key: &[u8], nonce: &[u8], plaintext: &[u8]) -> Vec<u8> {
            seal(key, nonce, plaintext)
        }
        fn aes_256_gcm_open(&self, key: &[u8], nonce: &[u8], ciphertext: &[u8]) -> Option<Vec<u8>> {
            open(key, nonce, ciphertext)
        }
        fn aes_128_cbc_encrypt(&self, key: &[u8], iv: &[u8], plaintext: &[u8]) -> Vec<u8> {
            seal(key, iv, plaintext)
        }
        fn aes_128_cbc_decrypt(&self, key: &[u8], iv: &[u8], ciphertext: &[u8]) -> Option<Vec<u8>> {
            open(key, iv, ciphertext)
        }
        fn random_bytes(&self, out: &mut [u8]) {
            for (i, byte) in out.iter_mut().enumerate() {
                *byte = mix(i as u64).to_le_bytes()[0];
            }
        }
    }

    /// The encryptor of the C++ `GetTestEncryptorForTesting`: one key, under the
    /// provider "TEST".
    fn test_encryptor() -> Encryptor {
        let mut keys = KeyRing::new();
        keys.insert(
            "TEST".to_owned(),
            Some(Key::new(
                &[7u8; Key::AES256_GCM_KEY_SIZE],
                Algorithm::kAES256GCM,
            )),
        );
        Encryptor::new(keys, "TEST", Arc::new(FakeCipher))
    }

    #[test]
    fn basic_constructor() {
        let id = 42;
        let size = 10;
        let command = SessionCommand::new(id, size);

        assert_eq!(id, command.id());
        assert_eq!(usize::from(size), command.contents().len());
        // The contents start as zeros.
        for &byte in command.contents() {
            assert_eq!(0, byte);
        }
    }

    #[test]
    fn pickle_constructor() {
        let id = 42;
        let mut pickle = Pickle::new();
        pickle.write_string("hello");
        pickle.write_int(123);

        let command = SessionCommand::from_pickle(id, &pickle);

        assert_eq!(id, command.id());
        assert_eq!(pickle.size(), command.contents().len());
        // The contents are the pickle's bytes.
        assert_eq!(pickle.as_bytes().as_slice(), command.contents());
    }

    #[test]
    fn get_contents() {
        let id = 42;
        let size = 5;
        let mut command = SessionCommand::new(id, size);
        command.contents_mut().copy_from_slice(&[1, 2, 3, 4, 5]);

        let mut dest2 = vec![0u8; usize::from(size)];
        assert!(command.get_contents(&mut dest2));

        assert_eq!(1, dest2[0]);
        assert_eq!(2, dest2[1]);
        assert_eq!(3, dest2[2]);
        assert_eq!(4, dest2[3]);
        assert_eq!(5, dest2[4]);
    }

    #[test]
    fn get_contents_with_wrong_size_returns_false() {
        let id = 42;
        let size = 5;
        let mut command = SessionCommand::new(id, size);
        command.contents_mut().copy_from_slice(&[1, 2, 3, 4, 5]);

        // A wrong size returns false.
        let mut dest = vec![0u8; usize::from(size) + 1];
        assert!(!command.get_contents(&mut dest));
    }

    #[test]
    fn get_contents_struct_copies_the_bytes_of_the_value() {
        let value: u32 = 0x0102_0304;
        let mut command = SessionCommand::new(1, 4);
        command.contents_mut().copy_from_slice(&value.to_ne_bytes());

        let mut dest: u32 = 0;
        assert!(command.get_contents_struct(&mut dest));
        assert_eq!(dest, value);

        let mut array = [0u16; 2];
        let mut wide = SessionCommand::new(2, 4);
        wide.contents_mut().copy_from_slice(&[1, 0, 2, 0]);
        assert!(wide.get_contents_struct(&mut array));
        assert_eq!(array, [1, 2]);
    }

    #[test]
    fn get_contents_struct_with_wrong_size_changes_nothing() {
        let mut command = SessionCommand::new(1, 3);
        command.contents_mut().copy_from_slice(&[9, 9, 9]);

        let mut dest: u32 = 7;
        assert!(!command.get_contents_struct(&mut dest));
        assert_eq!(dest, 7);
    }

    fn get_serialized_size_impl(encrypted: bool) {
        let encryptor = test_encryptor();
        let encryptor_arg = if encrypted { Some(&encryptor) } else { None };
        let id = 42;
        let contents = b"session_data";
        let mut command = SessionCommand::new(id, contents.len() as SizeType);
        command.contents_mut().copy_from_slice(contents);
        let serialized = command.serialize(encryptor_arg);

        // Not enough data for the size field.
        let size_field_size = if encrypted {
            size_of::<u32>()
        } else {
            size_of::<u16>()
        };
        assert_eq!(
            None,
            SessionCommand::get_serialized_size(
                serialized.get(..size_field_size - 1).unwrap_or_default(),
                encrypted
            )
        );

        // Enough data for the size.
        let size = SessionCommand::get_serialized_size(&serialized, encrypted);
        assert_eq!(Some(serialized.len()), size);

        // The exact size, even if more data is available.
        let mut padded_serialized = serialized.clone();
        padded_serialized.push(0);
        let size = SessionCommand::get_serialized_size(&padded_serialized, encrypted);
        assert_eq!(Some(serialized.len()), size);
    }

    #[test]
    fn get_serialized_size_cleartext() {
        get_serialized_size_impl(false);
    }

    #[test]
    fn get_serialized_size_encrypted() {
        get_serialized_size_impl(true);
    }

    #[test]
    fn contents_as_pickle() {
        let mut pickle = Pickle::new();
        pickle.write_string("test_string");
        pickle.write_int(456);
        let command = SessionCommand::from_pickle(1, &pickle);

        let mut iter = command.contents_as_pickle();
        assert_eq!(Some(b"test_string".as_slice()), iter.read_string());

        assert_eq!(Some(456), iter.read_int());
    }

    #[test]
    fn clone() {
        let id = 42;
        let size = 5;
        let mut command = SessionCommand::new(id, size);
        command.contents_mut().copy_from_slice(&[1, 2, 3, 4, 5]);

        let mut clone = command.clone_command();
        assert_eq!(command.id(), clone.id());
        assert_eq!(command.contents(), clone.contents());

        clone.contents_mut()[0] = 99;
        assert_ne!(command.contents(), clone.contents());
    }

    #[test]
    fn clone_preserves_max_size_type_contents() {
        let id = 42;
        let max_size = SizeType::MAX;
        let mut command = SessionCommand::new(id, max_size);
        command.contents_mut()[0] = 7;
        command.contents_mut()[usize::from(max_size) - 1] = 9;

        let clone = command.clone_command();
        assert_eq!(command, *clone);
    }

    // The C++ test is compiled only without DCHECK, and `from_pickle` has a
    // debug_assert like its DCHECK.
    #[cfg(not(debug_assertions))]
    #[test]
    fn clone_preserves_oversized_pickle_without_size_wrap() {
        let mut pickle = Pickle::new();
        pickle.write_string(vec![b'a'; SessionCommand::MAX_CONTENT_SIZE + 100]);
        assert!(pickle.size() > usize::from(SizeType::MAX));

        let command = SessionCommand::from_pickle(42, &pickle);
        let clone = command.clone_command();
        assert_eq!(command, *clone);
    }

    fn serialize_and_deserialize_impl(encrypted: bool) {
        let encryptor = test_encryptor();
        let encryptor_arg = if encrypted { Some(&encryptor) } else { None };
        let id = 42;
        let contents = b"session_data";
        let mut command = SessionCommand::new(id, contents.len() as SizeType);
        command.contents_mut().copy_from_slice(contents);

        let serialized = command.serialize(encryptor_arg);

        if encrypted {
            // The size is larger than the size field, the id and the contents.
            assert!(serialized.len() > SIZE_OF_ENCRYPTED_SIZE_FIELD + SIZE_OF_ID + contents.len());
        } else {
            assert_eq!(
                SIZE_OF_SIZE_FIELD + SIZE_OF_ID + contents.len(),
                serialized.len()
            );
        }

        let deserialized = SessionCommand::deserialize(&serialized, encryptor_arg);
        let deserialized = deserialized.expect("deserialize");
        assert_eq!(id, deserialized.id());
        assert_eq!(contents.len(), deserialized.contents().len());
        assert_eq!(contents.as_slice(), deserialized.contents());
    }

    #[test]
    fn serialize_and_deserialize_cleartext() {
        serialize_and_deserialize_impl(false);
    }

    #[test]
    fn serialize_and_deserialize_encrypted() {
        serialize_and_deserialize_impl(true);
    }

    fn serialize_and_deserialize_empty_impl(encrypted: bool) {
        let encryptor = test_encryptor();
        let encryptor_arg = if encrypted { Some(&encryptor) } else { None };
        let id = 42;
        let command = SessionCommand::new(id, 0);

        let serialized = command.serialize(encryptor_arg);
        let deserialized = SessionCommand::deserialize(&serialized, encryptor_arg);
        let deserialized = deserialized.expect("deserialize");
        assert_eq!(id, deserialized.id());
        assert_eq!(0, deserialized.contents().len());
    }

    #[test]
    fn serialize_and_deserialize_empty_cleartext() {
        serialize_and_deserialize_empty_impl(false);
    }

    #[test]
    fn serialize_and_deserialize_empty_encrypted() {
        serialize_and_deserialize_empty_impl(true);
    }

    #[test]
    fn serialize_truncates_large_contents() {
        let id = 42;
        let exceeding_size = SizeType::MAX;
        let command = SessionCommand::new(id, exceeding_size);
        assert_eq!(usize::from(exceeding_size), command.contents().len());

        let serialized = command.serialize(None);

        // The contents are truncated to MAX_CONTENT_SIZE.
        let expected_size = SIZE_OF_SIZE_FIELD + SIZE_OF_ID + SessionCommand::MAX_CONTENT_SIZE;
        assert_eq!(expected_size, serialized.len());

        // Deserializing yields MAX_CONTENT_SIZE bytes of content.
        let deserialized = SessionCommand::deserialize(&serialized, None);
        let deserialized = deserialized.expect("deserialize");
        assert_eq!(
            SessionCommand::MAX_CONTENT_SIZE,
            deserialized.contents().len()
        );
    }

    #[test]
    fn deserialize_cleartext_errors() {
        // Too small to contain a size_type.
        assert!(SessionCommand::deserialize(&[1], None).is_none());

        // The size field says more data than is available: 10 in little endian,
        // with only 1 byte after it.
        let bad_size_data = [10u8, 0, 0];
        assert!(SessionCommand::deserialize(&bad_size_data, None).is_none());

        // The size field is smaller than the id.
        let bad_size_data2 = [0u8, 0];
        assert!(SessionCommand::deserialize(&bad_size_data2, None).is_none());
    }

    #[test]
    fn deserialize_encrypted_errors() {
        let encryptor = test_encryptor();

        // Too small to contain an encrypted size field.
        assert!(SessionCommand::deserialize(&[1, 2, 3], Some(&encryptor)).is_none());

        // The size field says more data than is available.
        let bad_size_data = [10u8, 0, 0, 0, 0, 0];
        assert!(SessionCommand::deserialize(&bad_size_data, Some(&encryptor)).is_none());

        // Valid size, but the ciphertext does not decrypt.
        let bad_crypto_data = [4u8, 0, 0, 0, 1, 2, 3, 4];
        assert!(SessionCommand::deserialize(&bad_crypto_data, Some(&encryptor)).is_none());
    }
}
