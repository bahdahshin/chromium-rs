// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/enterprise/encryption/encrypted_cache_file.{h,cc}`.
//!
//! `EncryptedCacheFile` is a decorator of [`CacheFile`]. The file is split
//! into chunks of `CHUNK_DATA_SIZE` bytes, and each chunk is sealed with its
//! own nonce, so that chunks cannot be moved or dropped unnoticed. The
//! primitives, the AEAD library and the random bytes are given by the caller.

use std::cmp::{max, min};
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use crypto_s1::primitives::Primitives;
use crypto_s1::process_bound_string::ProcessBoundString;
use crypto_s2::aead::AeadLibrary;
use net_http_s4::cache_file::CacheFile;
use net_http_s4::disk_cache::{FileError, FileInfo};
use services_network_s1::enterprise::encryption::chunked_encryptor::{
    create_header, parse_header, ChunkedEncryptor, EncryptionContext, EncryptionError,
    AUTH_TAG_SIZE, CHUNK_DATA_SIZE, ENCRYPTED_CHUNK_SIZE, HEADER_SIZE,
};
use third_party_api::crypto::SecureRandom;

/// `network::enterprise_encryption::DecryptionFailureReason`. Do not reorder
/// or delete existing values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecryptionFailureReason {
    /// `kReadPastEof`.
    ReadPastEof = 0,
    /// `kUnderlyingReadFailed`.
    UnderlyingReadFailed = 1,
    /// `kCiphertextTooShort`.
    CiphertextTooShort = 2,
    /// `kAeadOpenFailed`.
    AeadOpenFailed = 3,
}

/// `kMaxValue` of [`DecryptionFailureReason`].
pub const DECRYPTION_FAILURE_REASON_MAX_VALUE: DecryptionFailureReason =
    DecryptionFailureReason::AeadOpenFailed;

/// `network::enterprise_encryption::DecryptionSource`: the path that caused
/// the decryption of a chunk. Do not reorder or delete existing values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecryptionSource {
    /// `kRead`.
    Read = 0,
    /// `kWrite`.
    Write = 1,
    /// `kEnsurePreviousNotLast`.
    EnsurePreviousNotLast = 2,
    /// `kTruncate`.
    Truncate = 3,
}

/// `kMaxValue` of [`DecryptionSource`].
pub const DECRYPTION_SOURCE_MAX_VALUE: DecryptionSource = DecryptionSource::Truncate;

/// The services that `EncryptedCacheFile` uses: the AEAD library, the
/// primitives for the key derivation, the random bytes for new headers, and
/// the histograms that it records.
pub struct CryptoDeps<L: AeadLibrary> {
    /// The AEAD library (AES-256-GCM-SIV).
    pub lib: Rc<L>,
    /// The HKDF of the key derivation.
    pub primitives: Rc<dyn Primitives>,
    /// The random bytes of new headers.
    pub rng: Rc<dyn SecureRandom>,
    /// The histograms that are recorded by the file.
    pub histograms: Histograms,
}

impl<L: AeadLibrary> Clone for CryptoDeps<L> {
    fn clone(&self) -> Self {
        Self {
            lib: Rc::clone(&self.lib),
            primitives: Rc::clone(&self.primitives),
            rng: Rc::clone(&self.rng),
            histograms: self.histograms.clone(),
        }
    }
}

/// `GetDecryptionSourceSuffix`: the suffix of the decryption histograms.
fn get_decryption_source_suffix(source: DecryptionSource) -> &'static str {
    match source {
        DecryptionSource::Read => "Read",
        DecryptionSource::Write => "Write",
        DecryptionSource::EnsurePreviousNotLast => "EnsurePreviousNotLast",
        DecryptionSource::Truncate => "Truncate",
    }
}

/// `network::enterprise_encryption::EncryptedCacheFile`: a [`CacheFile`] that
/// encrypts what `file` stores.
///
/// `encryptor_` of the C++ is kept as the [`EncryptionContext`] of the file:
/// the [`ChunkedEncryptor`] is built from it for each operation. That keeps
/// the file free of borrows, so that it can be boxed as a `'static` object.
pub struct EncryptedCacheFile<L: AeadLibrary> {
    file: Box<dyn CacheFile>,
    key: ProcessBoundString,
    deps: CryptoDeps<L>,
    context: Option<EncryptionContext>,
    initialized: bool,
}

/// `GetPhysicalOffset`.
fn get_physical_offset(chunk_index: u32) -> i64 {
    HEADER_SIZE as i64 + i64::from(chunk_index) * ENCRYPTED_CHUNK_SIZE as i64
}

/// `GetChunkIndex`. The C++ converts the quotient to `uint32_t`, which keeps
/// the low 32 bits. The `as` cast does the same.
fn get_chunk_index(offset: i64) -> u32 {
    (offset / CHUNK_DATA_SIZE as i64) as u32
}

/// `GetLogicalChunkStart`.
fn get_logical_chunk_start(chunk_index: u32) -> i64 {
    i64::from(chunk_index) * CHUNK_DATA_SIZE as i64
}

/// `EncryptedCacheFile::GetLength`'s view of the physical length. Returns the
/// logical length for a physical file length.
fn logical_length_of(file_length: i64) -> i64 {
    if file_length <= HEADER_SIZE as i64 {
        return 0;
    }
    // Calculate raw size of encrypted content without the header.
    let content_length = file_length - HEADER_SIZE as i64;
    let full_chunks = content_length / ENCRYPTED_CHUNK_SIZE as i64;
    let remainder = content_length % ENCRYPTED_CHUNK_SIZE as i64;

    if remainder == 0 {
        return full_chunks * CHUNK_DATA_SIZE as i64;
    }

    if remainder < AUTH_TAG_SIZE as i64 {
        // A valid partial chunk must have at least an auth tag. If not, the
        // valid length is up to the last chunk.
        return full_chunks * CHUNK_DATA_SIZE as i64;
    }

    // Return logical size.
    full_chunks * CHUNK_DATA_SIZE as i64 + (remainder - AUTH_TAG_SIZE as i64)
}

impl<L: AeadLibrary> EncryptedCacheFile<L> {
    /// `EncryptedCacheFile(file, primary_key)`. The key is copied.
    pub fn new(
        file: Box<dyn CacheFile>,
        primary_key: &ProcessBoundString,
        deps: CryptoDeps<L>,
    ) -> Self {
        Self {
            file,
            key: primary_key.clone(),
            deps,
            context: None,
            initialized: false,
        }
    }

    /// `IsValid`.
    pub fn is_valid(&self) -> bool {
        self.file.is_valid()
    }

    /// `error_details`.
    pub fn error_details(&self) -> FileError {
        self.file.error_details()
    }

    /// `Read`. Returns `None` on a decryption or read failure. Returns the
    /// number of bytes copied into `data`, which may be less than `data.len()`
    /// at the end of the file.
    pub fn read(&mut self, offset: i64, data: &mut [u8]) -> Option<usize> {
        if !self.ensure_initialized() {
            return None;
        }

        if data.is_empty() {
            return Some(0);
        }

        let data_len = data.len() as i64;
        let start_chunk_index = get_chunk_index(offset);
        let end_chunk_index = get_chunk_index(offset.wrapping_add(data_len).wrapping_sub(1));
        let mut bytes_read: usize = 0;

        let file_length = self.file.get_length();

        // Decrypt all chunks intersecting with the read range.
        let mut chunk_index = start_chunk_index;
        loop {
            if chunk_index > end_chunk_index {
                break;
            }
            // Stop reading if we've reached the physical end of the file. This
            // prevents large read buffers from overshooting the physical file
            // length and triggering decryption failures.
            if get_physical_offset(chunk_index) >= file_length {
                break;
            }

            let Some(plaintext) = self.read_and_decrypt_chunk(chunk_index, DecryptionSource::Read)
            else {
                self.record_read_result(EncryptionError::DecryptionFailed);
                return None;
            };

            let chunk_start = get_logical_chunk_start(chunk_index);
            let chunk_end = chunk_start.wrapping_add(plaintext.len() as i64);

            let read_start = max(offset, chunk_start);
            let read_end = min(offset.wrapping_add(data_len), chunk_end);

            if read_start < read_end {
                // Copy the necessary slice of the chunk to the output buffer.
                let copy_size = (read_end - read_start) as usize;
                let dest_offset = (read_start - offset) as usize;
                let src_offset = (read_start - chunk_start) as usize;

                let dest = data.get_mut(dest_offset..dest_offset + copy_size);
                let src = plaintext.get(src_offset..src_offset + copy_size);
                match (dest, src) {
                    (Some(dest), Some(src)) => dest.copy_from_slice(src),
                    // Cannot happen: the range is within the chunk and `data`.
                    _ => return None,
                }
                bytes_read += copy_size;
            } else {
                // The chunk has no data in the range (at EOF), so stop.
                break;
            }
            chunk_index = match chunk_index.checked_add(1) {
                Some(next) => next,
                None => break,
            };
        }
        if bytes_read == 0 {
            return Some(0);
        }

        self.record_read_result(EncryptionError::Success);
        Some(bytes_read)
    }

    /// `Write`. Returns `None` on failure, otherwise the number of bytes
    /// written.
    pub fn write(&mut self, offset: i64, data: &[u8]) -> Option<usize> {
        if !self.ensure_initialized() {
            return None;
        }

        if data.is_empty() {
            return Some(0);
        }

        let data_len = data.len() as i64;
        let mut current_logical_length = self.get_length();
        let new_logical_length = max(current_logical_length, offset.wrapping_add(data_len));

        let start_chunk_index = get_chunk_index(offset);
        let end_chunk_index = get_chunk_index(offset.wrapping_add(data_len).wrapping_sub(1));

        // Determine if we are extending the file and need to update the "last
        // chunk" flag.
        let mut old_last_chunk_index: u32 = 0;
        if current_logical_length > 0 {
            old_last_chunk_index = get_chunk_index(current_logical_length - 1);
        }

        // Handle separate writes (gaps) correctly by filling them with encrypted
        // zeros.
        if offset > current_logical_length {
            if !self.set_length(offset) {
                return None;
            }
            // Update length after extension.
            current_logical_length = offset;
            old_last_chunk_index = 0;
            if current_logical_length > 0 {
                old_last_chunk_index = get_chunk_index(current_logical_length - 1);
            }
        }

        // If write starts after the old last chunk, pad and re-encrypt the old
        // last chunk to the full chunk size.
        if current_logical_length > 0
            && start_chunk_index > old_last_chunk_index
            && !self.ensure_previous_chunk_not_last(new_logical_length)
        {
            return None;
        }

        let new_last_chunk_index = get_chunk_index(new_logical_length.wrapping_sub(1));

        let mut bytes_written: usize = 0;

        // Write all chunks intersecting with the write range.
        let mut chunk_index = start_chunk_index;
        loop {
            if chunk_index > end_chunk_index {
                break;
            }
            // Add the flag if this is the last chunk of the file, to prevent
            // truncation attacks.
            let is_last_chunk = chunk_index == new_last_chunk_index;

            // Calculate the range intersection and slice the input data for the
            // bytes of this chunk.
            let chunk_start = get_logical_chunk_start(chunk_index);
            let write_start = max(offset, chunk_start);
            let write_end = min(
                offset.wrapping_add(data_len),
                chunk_start.wrapping_add(CHUNK_DATA_SIZE as i64),
            );

            let chunk_write_size = (write_end - write_start) as usize;
            let chunk_write_offset = (write_start - chunk_start) as usize;
            let data_to_write = data.get(bytes_written..bytes_written + chunk_write_size)?;

            let is_new_chunk = current_logical_length == 0 || chunk_index > old_last_chunk_index;

            if !self.write_chunk(
                chunk_index,
                chunk_write_offset,
                data_to_write,
                is_new_chunk,
                is_last_chunk,
            ) {
                return None;
            }

            bytes_written += chunk_write_size;
            chunk_index = match chunk_index.checked_add(1) {
                Some(next) => next,
                None => break,
            };
        }

        self.record_write_result(EncryptionError::Success);
        Some(bytes_written)
    }

    /// `GetInfo`: the information of the physical file, with the logical size.
    pub fn get_info(&mut self, file_info: &mut FileInfo) -> bool {
        if !self.file.get_info(file_info) {
            return false;
        }
        file_info.size = self.get_length();
        true
    }

    /// `GetLength`: the logical length. Returns 0 if the file cannot be
    /// initialized.
    pub fn get_length(&mut self) -> i64 {
        if !self.ensure_initialized() {
            return 0;
        }
        let file_length = self.file.get_length();
        logical_length_of(file_length)
    }

    /// `SetLength`. Truncates the file, or extends it with encrypted zeros.
    pub fn set_length(&mut self, length: i64) -> bool {
        if length < 0 {
            return false;
        }
        if !self.ensure_initialized() {
            return false;
        }

        let mut current_len = self.get_length();

        if length == current_len {
            return true;
        }

        if length == 0 {
            // No chunks to re-encrypt, just truncate to the header size.
            return self.file.set_length(HEADER_SIZE as i64);
        }

        // Truncation case.
        if length < current_len {
            let new_last_chunk_index = get_chunk_index(length - 1);
            let len_in_chunk = (length - get_logical_chunk_start(new_last_chunk_index)) as usize;

            // Read the existing data of this chunk to preserve it, and resize it
            // to the new length.
            let Some(mut plaintext) =
                self.read_and_decrypt_chunk(new_last_chunk_index, DecryptionSource::Truncate)
            else {
                return false;
            };
            plaintext.resize(len_in_chunk, 0);

            // To avoid partial-update overhead in `WriteChunk`, the encryption is
            // inlined here.
            let Some(context) = self.context.as_ref() else {
                return false;
            };
            let encryptor = ChunkedEncryptor::new(self.deps.lib.as_ref(), context);
            let ciphertext = encryptor.encrypt_chunk(&plaintext, new_last_chunk_index, true);
            let offset = get_physical_offset(new_last_chunk_index);
            if !self.file.write_and_check(offset, &ciphertext) {
                return false;
            }
            let new_phys_len = offset + plaintext.len() as i64 + AUTH_TAG_SIZE as i64;
            return self.file.set_length(new_phys_len);
        }

        // Extension case.
        // A 32KB buffer of zeros is used to batch the writes of encrypted zeros.
        // This is for optimization only, to minimize allocation sizes for large
        // extensions.
        const MAX_PADDING_CHUNK_SIZE: i64 = 32 * 1024;

        // The zeros are encrypted by `write`. The OS cannot pad with zeros,
        // because zeros are not valid ciphertext in this scheme.
        let mut zeros = vec![0u8; min(length - current_len, MAX_PADDING_CHUNK_SIZE) as usize];

        while current_len < length {
            let write_size = min(length - current_len, zeros.len() as i64) as usize;
            if write_size != zeros.len() {
                zeros.truncate(write_size);
            }

            if self.write(current_len, &zeros).is_none() {
                return false;
            }

            current_len += write_size as i64;
        }

        true
    }

    /// `ReadAndCheck`: true if all of `data` was read.
    pub fn read_and_check(&mut self, offset: i64, data: &mut [u8]) -> bool {
        let len = data.len();
        matches!(self.read(offset, data), Some(n) if n == len)
    }

    /// `WriteAndCheck`: true if all of `data` was written.
    pub fn write_and_check(&mut self, offset: i64, data: &[u8]) -> bool {
        matches!(self.write(offset, data), Some(n) if n == data.len())
    }

    /// `EnsureInitialized`: reads or writes the header, and creates the
    /// encryptor. Returns false if the file cannot be used.
    fn ensure_initialized(&mut self) -> bool {
        if self.initialized {
            return true;
        }

        let file_length = self.file.get_length();
        if file_length < 0 {
            return false;
        }

        if file_length == 0 {
            // New file: create and write the header.
            let key_bytes = self.key.secure_value();
            let result = create_header(
                self.deps.primitives.as_ref(),
                self.deps.rng.as_ref(),
                key_bytes.as_slice(),
            );
            let (header, context) = match result {
                Ok(pair) => pair,
                Err(error) => {
                    self.record_open_result(error);
                    return false;
                }
            };
            if !self.file.write_and_check(0, &header) {
                return false;
            }
            self.context = Some(context);
        } else {
            // Existing file: read and parse the header.
            if file_length < HEADER_SIZE as i64 {
                self.record_open_result(EncryptionError::InvalidHeader);
                return false;
            }

            let mut header_bytes = vec![0u8; HEADER_SIZE];
            if !self.file.read_and_check(0, &mut header_bytes) {
                return false;
            }

            let key_bytes = self.key.secure_value();
            let context = match parse_header(
                self.deps.primitives.as_ref(),
                &header_bytes,
                key_bytes.as_slice(),
            ) {
                Ok(context) => context,
                Err(error) => {
                    self.record_open_result(error);
                    return false;
                }
            };
            self.context = Some(context);
        }

        self.record_open_result(EncryptionError::Success);
        self.initialized = true;
        true
    }

    /// `WriteChunk`: writes into one chunk. Handles partial updates by
    /// read-modify-write, and new chunks.
    fn write_chunk(
        &mut self,
        chunk_index: u32,
        offset_in_chunk: usize,
        data_to_write: &[u8],
        is_new_chunk: bool,
        is_last_chunk: bool,
    ) -> bool {
        let chunk_write_size = data_to_write.len();
        let mut plaintext_buf: Vec<u8>;

        // Optimization: no need to read the existing data for a full overwrite.
        let full_overwrite = offset_in_chunk == 0 && chunk_write_size == CHUNK_DATA_SIZE;

        if full_overwrite {
            plaintext_buf = data_to_write.to_vec();
        } else if is_new_chunk {
            // New chunk, partial write: pad the unwritten areas with zeros, so
            // that the encrypted data is defined.
            let new_size = offset_in_chunk + chunk_write_size;
            plaintext_buf = vec![0u8; new_size];
            let Some(dest) = plaintext_buf.get_mut(offset_in_chunk..new_size) else {
                return false;
            };
            dest.copy_from_slice(data_to_write);
        } else {
            // Existing chunk, partial write: read-modify-write.
            let Some(mut existing) =
                self.read_and_decrypt_chunk(chunk_index, DecryptionSource::Write)
            else {
                return false;
            };
            // Extend if the write goes past the end.
            let end = offset_in_chunk + chunk_write_size;
            if end > existing.len() {
                existing.resize(end, 0);
            }
            let Some(dest) = existing.get_mut(offset_in_chunk..end) else {
                return false;
            };
            dest.copy_from_slice(data_to_write);
            plaintext_buf = existing;
        }

        let Some(context) = self.context.as_ref() else {
            return false;
        };
        let encryptor = ChunkedEncryptor::new(self.deps.lib.as_ref(), context);
        let ciphertext = encryptor.encrypt_chunk(&plaintext_buf, chunk_index, is_last_chunk);
        let offset = get_physical_offset(chunk_index);
        self.file.write_and_check(offset, &ciphertext)
    }

    /// `ReadAndDecryptChunk`: reads and decrypts one chunk. Records the reason
    /// of a failure.
    fn read_and_decrypt_chunk(
        &mut self,
        chunk_index: u32,
        source: DecryptionSource,
    ) -> Option<Vec<u8>> {
        let file_length = self.file.get_length();
        let chunk_offset = get_physical_offset(chunk_index);

        if chunk_offset >= file_length {
            // Reading past EOF.
            self.record_decryption_failure_details(
                chunk_index,
                DecryptionFailureReason::ReadPastEof,
                source,
            );
            return None;
        }

        let mut to_read = ENCRYPTED_CHUNK_SIZE;
        let mut is_last_chunk = false;

        if chunk_offset + ENCRYPTED_CHUNK_SIZE as i64 >= file_length {
            to_read = (file_length - chunk_offset) as usize;
            is_last_chunk = true;
        }

        let mut ciphertext = vec![0u8; to_read];
        if !self.file.read_and_check(chunk_offset, &mut ciphertext) {
            self.record_decryption_failure_details(
                chunk_index,
                DecryptionFailureReason::UnderlyingReadFailed,
                source,
            );
            return None;
        }

        let context = self.context.as_ref()?;
        let encryptor = ChunkedEncryptor::new(self.deps.lib.as_ref(), context);
        match encryptor.decrypt_chunk(&ciphertext, chunk_index, is_last_chunk) {
            Ok(plaintext) => Some(plaintext),
            Err(_) => {
                let reason = if ciphertext.len() < AUTH_TAG_SIZE {
                    DecryptionFailureReason::CiphertextTooShort
                } else {
                    DecryptionFailureReason::AeadOpenFailed
                };
                self.record_decryption_failure_details(chunk_index, reason, source);
                None
            }
        }
    }

    /// `EnsurePreviousChunkNotLast`: when the file is extended beyond its last
    /// chunk, that chunk is padded and encrypted again without the last-chunk
    /// flag.
    fn ensure_previous_chunk_not_last(&mut self, new_logical_length: i64) -> bool {
        let current_len = self.get_length();
        if current_len == 0 {
            return true;
        }

        let old_last_chunk_index = get_chunk_index(current_len - 1);
        let mut new_last_chunk_index: u32 = 0;
        if new_logical_length > 0 {
            new_last_chunk_index = get_chunk_index(new_logical_length - 1);
        }

        // If the file is extended beyond the old last chunk, that chunk is no
        // longer the last one, and it must be encrypted again.
        if new_logical_length > current_len && new_last_chunk_index > old_last_chunk_index {
            let Some(mut data) = self.read_and_decrypt_chunk(
                old_last_chunk_index,
                DecryptionSource::EnsurePreviousNotLast,
            ) else {
                self.record_read_result(EncryptionError::DecryptionFailed);
                return false;
            };
            // Pad to the full chunk size, as the chunk is no longer the last one.
            if data.len() < CHUNK_DATA_SIZE {
                data.resize(CHUNK_DATA_SIZE, 0);
            }

            // Encrypt again without the last-chunk flag. The offset is 0 and the
            // size is the full chunk, so that `write_chunk` takes the full
            // overwrite path.
            if !self.write_chunk(old_last_chunk_index, 0, &data, false, false) {
                return false;
            }
        }

        true
    }

    /// `RecordOpenResult`.
    fn record_open_result(&self, error: EncryptionError) {
        self.deps.histograms.record(OPEN_RESULT, error as i64);
    }

    /// `RecordReadResult`.
    fn record_read_result(&self, error: EncryptionError) {
        self.deps.histograms.record(READ_RESULT, error as i64);
    }

    /// `RecordWriteResult`.
    fn record_write_result(&self, error: EncryptionError) {
        self.deps.histograms.record(WRITE_RESULT, error as i64);
    }

    /// `RecordDecryptionFailureDetails`.
    fn record_decryption_failure_details(
        &self,
        chunk_index: u32,
        reason: DecryptionFailureReason,
        source: DecryptionSource,
    ) {
        let suffix = get_decryption_source_suffix(source);
        self.deps.histograms.record(
            &format!("Enterprise.EncryptedCache.{suffix}.DecryptionFailureReason"),
            reason as i64,
        );
        self.deps.histograms.record(
            &format!("Enterprise.EncryptedCache.{suffix}.DecryptionFailureChunkIndex"),
            i64::from(chunk_index),
        );
    }
}

/// `Enterprise.EncryptedCache.Open.Result`.
const OPEN_RESULT: &str = "Enterprise.EncryptedCache.Open.Result";
/// `Enterprise.EncryptedCache.Read.Result`.
const READ_RESULT: &str = "Enterprise.EncryptedCache.Read.Result";
/// `Enterprise.EncryptedCache.Write.Result`.
const WRITE_RESULT: &str = "Enterprise.EncryptedCache.Write.Result";

impl<L: AeadLibrary> CacheFile for EncryptedCacheFile<L> {
    fn is_valid(&self) -> bool {
        EncryptedCacheFile::is_valid(self)
    }

    fn error_details(&self) -> FileError {
        EncryptedCacheFile::error_details(self)
    }

    fn read(&mut self, offset: i64, data: &mut [u8]) -> Option<usize> {
        EncryptedCacheFile::read(self, offset, data)
    }

    fn write(&mut self, offset: i64, data: &[u8]) -> Option<usize> {
        EncryptedCacheFile::write(self, offset, data)
    }

    fn get_info(&mut self, file_info: &mut FileInfo) -> bool {
        EncryptedCacheFile::get_info(self, file_info)
    }

    fn get_length(&mut self) -> i64 {
        EncryptedCacheFile::get_length(self)
    }

    fn set_length(&mut self, length: i64) -> bool {
        EncryptedCacheFile::set_length(self, length)
    }

    fn read_and_check(&mut self, offset: i64, data: &mut [u8]) -> bool {
        EncryptedCacheFile::read_and_check(self, offset, data)
    }

    fn write_and_check(&mut self, offset: i64, data: &[u8]) -> bool {
        EncryptedCacheFile::write_and_check(self, offset, data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::hash::HashKind;
    use crypto_s1::kdf::ScryptParams;
    use crypto_s1::primitives::{HashState, HmacState};
    use crypto_s2::aead::Algorithm;
    use net_disk_cache_s1::basic_cache_file::BasicCacheFile;
    use services_network_s1::enterprise::encryption::chunked_encryptor::KEY_SIZE;
    use std::cell::Cell;
    use std::fs::OpenOptions;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Stands in for HKDF: a fixed mix of the inputs, so that the derived key
    /// depends on the key and the salt, as the HKDF output does.
    struct FakePrimitives;

    impl Primitives for FakePrimitives {
        fn hash_start(&self, _kind: HashKind) -> Box<dyn HashState> {
            panic!("hash_start is not used by the encrypted cache file")
        }

        fn hmac_start(&self, _kind: HashKind, _key: &[u8]) -> Box<dyn HmacState> {
            panic!("hmac_start is not used by the encrypted cache file")
        }

        fn hkdf(
            &self,
            kind: HashKind,
            secret: &[u8],
            salt: &[u8],
            info: &[u8],
            out: &mut [u8],
        ) -> bool {
            assert_eq!(kind, HashKind::Sha256);
            let mix = secret
                .iter()
                .chain(salt.iter())
                .chain(info.iter())
                .fold(0x5au8, |acc, byte| acc.rotate_left(3) ^ byte);
            for (i, slot) in out.iter_mut().enumerate() {
                *slot = mix.wrapping_add(i as u8);
            }
            true
        }

        fn pbkdf2_hmac_sha1(&self, _: &[u8], _: &[u8], _: u32, _: &mut [u8]) -> bool {
            false
        }

        fn scrypt(&self, _: &[u8], _: &[u8], _: &ScryptParams, _: &mut [u8]) -> bool {
            false
        }

        fn aes_cbc_encrypt(&self, _: &[u8], _: &[u8; 16], _: &[u8]) -> Vec<u8> {
            Vec::new()
        }

        fn aes_cbc_decrypt(&self, _: &[u8], _: &[u8; 16], _: &[u8]) -> Option<Vec<u8>> {
            None
        }

        fn aes_ctr(&self, _: &[u8], _: &[u8; 16], _: &[u8], _: &mut [u8]) -> bool {
            false
        }

        fn clear_errors(&self) {}
    }

    /// Stands in for the random bytes of the library: counts up from 1.
    #[derive(Default)]
    struct CountingRandom {
        next: Cell<u8>,
    }

    impl SecureRandom for CountingRandom {
        fn fill(&self, out: &mut [u8]) {
            for slot in out.iter_mut() {
                let value = self.next.get().wrapping_add(1);
                self.next.set(value);
                *slot = value;
            }
        }
    }

    /// A test double for the AEAD. It is not AES-GCM-SIV: the keystream is a
    /// mix of the key and the nonce, and the tag covers the key, nonce, data and
    /// associated data. It has the properties that the tests check: a round
    /// trip, and a failed open for a wrong key, nonce or data.
    struct FakeAeadLibrary;

    fn mix_byte(key: &[u8], nonce: &[u8], i: usize) -> u8 {
        let k = key.get(i % key.len().max(1)).copied().unwrap_or(0);
        let n = nonce.get(i % nonce.len().max(1)).copied().unwrap_or(0);
        k ^ n ^ (i as u8).wrapping_mul(7)
    }

    fn fake_tag(key: &[u8], nonce: &[u8], ad: &[u8], ct: &[u8]) -> [u8; AUTH_TAG_SIZE] {
        let mut tag = [0u8; AUTH_TAG_SIZE];
        for (i, byte) in key
            .iter()
            .chain(nonce.iter())
            .chain(ad.iter())
            .chain(ct.iter())
            .enumerate()
        {
            let slot = &mut tag[i % AUTH_TAG_SIZE];
            *slot = slot.rotate_left(5) ^ byte.wrapping_add(i as u8);
        }
        tag
    }

    impl AeadLibrary for FakeAeadLibrary {
        type Context = Vec<u8>;

        fn key_length(&self, _algorithm: Algorithm) -> usize {
            KEY_SIZE
        }

        fn nonce_length(&self, _algorithm: Algorithm) -> usize {
            12
        }

        fn max_overhead(&self, _algorithm: Algorithm) -> usize {
            AUTH_TAG_SIZE
        }

        fn init(&self, _algorithm: Algorithm, key: &[u8]) -> Option<Vec<u8>> {
            Some(key.to_vec())
        }

        fn seal(
            &self,
            ctx: &Vec<u8>,
            nonce: &[u8],
            plaintext: &[u8],
            additional_data: &[u8],
        ) -> Option<Vec<u8>> {
            let mut out: Vec<u8> = plaintext
                .iter()
                .enumerate()
                .map(|(i, byte)| byte ^ mix_byte(ctx, nonce, i))
                .collect();
            let tag = fake_tag(ctx, nonce, additional_data, &out);
            out.extend_from_slice(&tag);
            Some(out)
        }

        fn open(
            &self,
            ctx: &Vec<u8>,
            nonce: &[u8],
            ciphertext: &[u8],
            additional_data: &[u8],
        ) -> Option<Vec<u8>> {
            let split = ciphertext.len().checked_sub(AUTH_TAG_SIZE)?;
            let (body, tag) = ciphertext.split_at(split);
            if fake_tag(ctx, nonce, additional_data, body).as_slice() != tag {
                return None;
            }
            Some(
                body.iter()
                    .enumerate()
                    .map(|(i, byte)| byte ^ mix_byte(ctx, nonce, i))
                    .collect(),
            )
        }
    }

    /// Forwards to a [`BasicCacheFile`], and fails the reads when `fail_read` is
    /// set. The flag is shared with the test.
    struct MockCacheFile {
        delegate: Box<dyn CacheFile>,
        fail_read: Rc<Cell<bool>>,
    }

    impl CacheFile for MockCacheFile {
        fn is_valid(&self) -> bool {
            self.delegate.is_valid()
        }

        fn error_details(&self) -> FileError {
            self.delegate.error_details()
        }

        fn read(&mut self, offset: i64, data: &mut [u8]) -> Option<usize> {
            if self.fail_read.get() {
                return None;
            }
            self.delegate.read(offset, data)
        }

        fn write(&mut self, offset: i64, data: &[u8]) -> Option<usize> {
            self.delegate.write(offset, data)
        }

        fn get_info(&mut self, file_info: &mut FileInfo) -> bool {
            self.delegate.get_info(file_info)
        }

        fn get_length(&mut self) -> i64 {
            self.delegate.get_length()
        }

        fn set_length(&mut self, length: i64) -> bool {
            self.delegate.set_length(length)
        }

        fn read_and_check(&mut self, offset: i64, data: &mut [u8]) -> bool {
            if self.fail_read.get() {
                return false;
            }
            self.delegate.read_and_check(offset, data)
        }

        fn write_and_check(&mut self, offset: i64, data: &[u8]) -> bool {
            self.delegate.write_and_check(offset, data)
        }
    }

    static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

    /// A directory that is removed when the test ends.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let n = NEXT_DIR.fetch_add(1, Ordering::SeqCst);
            let path = std::env::temp_dir().join(format!(
                "services-network-s2-encrypted-cache-file-{}-{n}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            let _ = std::fs::create_dir_all(&path);
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The fixture of the C++ `EncryptedCacheFileTest`.
    struct Fixture {
        dir: TempDir,
        lib: Rc<FakeAeadLibrary>,
        primitives: Rc<dyn Primitives>,
        rng: Rc<dyn SecureRandom>,
        histograms: Histograms,
        key: [u8; KEY_SIZE],
    }

    impl Fixture {
        fn new() -> Self {
            let mut key = [0u8; KEY_SIZE];
            for (i, slot) in key.iter_mut().enumerate() {
                *slot = (i as u8).wrapping_mul(29).wrapping_add(11);
            }
            Self {
                dir: TempDir::new(),
                lib: Rc::new(FakeAeadLibrary),
                primitives: Rc::new(FakePrimitives),
                rng: Rc::new(CountingRandom::default()),
                histograms: Histograms::default(),
                key,
            }
        }

        fn deps(&self) -> CryptoDeps<FakeAeadLibrary> {
            CryptoDeps {
                lib: Rc::clone(&self.lib),
                primitives: Rc::clone(&self.primitives),
                rng: Rc::clone(&self.rng),
                histograms: self.histograms.clone(),
            }
        }

        fn key(&self) -> ProcessBoundString {
            ProcessBoundString::new(&self.key, true)
        }

        fn wrong_key(&self) -> ProcessBoundString {
            let mut wrong = self.key;
            wrong[0] ^= 0xFF;
            ProcessBoundString::new(&wrong, true)
        }

        fn path(&self) -> PathBuf {
            self.dir.0.join("test_file")
        }

        /// `CreateEncryptedFile`: opens the file, creating it if needed.
        fn create_encrypted(&self) -> EncryptedCacheFile<FakeAeadLibrary> {
            self.encrypted_with(&self.key(), true)
        }

        /// `OpenEncryptedFile`: opens the file, which must exist.
        fn open_encrypted(&self) -> EncryptedCacheFile<FakeAeadLibrary> {
            self.encrypted_with(&self.key(), false)
        }

        fn encrypted_with(
            &self,
            key: &ProcessBoundString,
            create: bool,
        ) -> EncryptedCacheFile<FakeAeadLibrary> {
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .create(create)
                .truncate(false)
                .open(self.path());
            EncryptedCacheFile::new(Box::new(BasicCacheFile::new(file)), key, self.deps())
        }

        /// Opens the file with `key`, and the given `fail_read` flag, through a
        /// mock that forwards to the file.
        fn encrypted_with_mock(
            &self,
            fail_read: Rc<Cell<bool>>,
        ) -> EncryptedCacheFile<FakeAeadLibrary> {
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(self.path());
            let mock = MockCacheFile {
                delegate: Box::new(BasicCacheFile::new(file)),
                fail_read,
            };
            EncryptedCacheFile::new(Box::new(mock), &self.key(), self.deps())
        }

        /// Flips the bits of one byte of the file at `offset`.
        fn corrupt_byte(&self, offset: u64) {
            use std::io::{Read, Seek, SeekFrom, Write};
            let mut file = OpenOptions::new()
                .read(true)
                .write(true)
                .open(self.path())
                .unwrap_for_test();
            file.seek(SeekFrom::Start(offset)).unwrap_for_test();
            let mut byte = [0u8];
            file.read_exact(&mut byte).unwrap_for_test();
            byte[0] ^= 0xFF;
            file.seek(SeekFrom::Start(offset)).unwrap_for_test();
            file.write_all(&byte).unwrap_for_test();
        }

        fn physical_length(&self) -> u64 {
            std::fs::metadata(self.path()).map(|m| m.len()).unwrap_or(0)
        }
    }

    /// Stands for `ASSERT_TRUE(...)` followed by the value.
    trait UnwrapForTest<T> {
        fn unwrap_for_test(self) -> T;
    }

    impl<T> UnwrapForTest<T> for Option<T> {
        fn unwrap_for_test(self) -> T {
            match self {
                Some(value) => value,
                None => panic!("expected a value"),
            }
        }
    }

    impl<T, E: std::fmt::Debug> UnwrapForTest<T> for Result<T, E> {
        fn unwrap_for_test(self) -> T {
            match self {
                Ok(value) => value,
                Err(error) => panic!("expected a value, got {error:?}"),
            }
        }
    }

    fn bytes(text: &str) -> &[u8] {
        text.as_bytes()
    }

    /// Bytes that are not repetitive, so that a wrong order shows.
    fn pattern(len: usize) -> Vec<u8> {
        (0..len)
            .map(|i| (i.wrapping_mul(131) % 251) as u8)
            .collect()
    }

    fn read_into(
        file: &mut EncryptedCacheFile<FakeAeadLibrary>,
        offset: i64,
        len: usize,
    ) -> Option<Vec<u8>> {
        let mut buffer = vec![0u8; len];
        let n = file.read(offset, &mut buffer)?;
        buffer.truncate(n);
        Some(buffer)
    }

    #[test]
    fn constructor_and_metadata() {
        let fixture = Fixture::new();
        let mut file = fixture.create_encrypted();
        assert!(file.is_valid());
        assert_eq!(0, file.get_length());
    }

    #[test]
    fn encryption_with_default_key() {
        let fixture = Fixture::new();
        let mut file = fixture.create_encrypted();
        assert!(file.is_valid());

        let data = bytes("Encrypted with dummy key");
        assert!(file.write(0, data).is_some());
        assert_eq!(data.len() as i64, file.get_length());

        let buffer = read_into(&mut file, 0, data.len()).unwrap_for_test();
        assert_eq!(data, buffer.as_slice());

        // The underlying file has the header, the payload and one auth tag.
        let expected_size = HEADER_SIZE as u64 + data.len() as u64 + AUTH_TAG_SIZE as u64;
        assert_eq!(expected_size, fixture.physical_length());

        // The stored bytes are not the plaintext.
        let raw = std::fs::read(fixture.path()).unwrap_for_test();
        let stored = raw
            .get(HEADER_SIZE..HEADER_SIZE + data.len())
            .unwrap_for_test();
        assert_ne!(data, stored);
    }

    #[test]
    fn simple_read_write() {
        let fixture = Fixture::new();
        let mut file = fixture.create_encrypted();

        let data = bytes("Testing data!");
        let written = file.write(0, data).unwrap_for_test();
        assert_eq!(data.len(), written);

        // Init happens on the first IO (write).
        let h = &fixture.histograms;
        assert_eq!(1, h.count(OPEN_RESULT, EncryptionError::Success as i64));
        assert_eq!(1, h.count(WRITE_RESULT, EncryptionError::Success as i64));

        let buffer = read_into(&mut file, 0, data.len()).unwrap_for_test();
        assert_eq!(data.len(), buffer.len());
        assert_eq!(data, buffer.as_slice());
        assert_eq!(1, h.count(READ_RESULT, EncryptionError::Success as i64));

        // Reading past the end, within the same chunk, reads nothing.
        assert_eq!(Some(0), file.read(100, &mut [0u8; 13]));
    }

    #[test]
    fn partial_read() {
        let fixture = Fixture::new();
        let mut file = fixture.create_encrypted();
        assert!(file.write(0, bytes("0123456789")).is_some());

        // Read "345" (offset 3, length 3).
        let buffer = read_into(&mut file, 3, 3).unwrap_for_test();
        assert_eq!(3, buffer.len());
        assert_eq!(b"345", buffer.as_slice());
    }

    #[test]
    fn persistence() {
        let mut fixture = Fixture::new();
        {
            let mut file = fixture.create_encrypted();
            assert!(file.write(0, bytes("Persistent Data")).is_some());
        }
        // Reopen, and check that the data reads back. Each block has its own
        // histograms, as each C++ `HistogramTester` does.
        fixture.histograms = Histograms::default();
        {
            let mut file = fixture.open_encrypted();
            let buffer = read_into(&mut file, 0, 15).unwrap_for_test();
            assert_eq!(bytes("Persistent Data"), buffer.as_slice());
            // The header was parsed, which is a success.
            assert_eq!(
                1,
                fixture
                    .histograms
                    .count(OPEN_RESULT, EncryptionError::Success as i64)
            );
        }
        // Reopening with the wrong key fails.
        fixture.histograms = Histograms::default();
        {
            let mut file = fixture.encrypted_with(&fixture.wrong_key(), false);
            let mut buffer = [0u8; 15];
            assert!(
                file.read(0, &mut buffer).is_none(),
                "Should fail with wrong key"
            );
            let h = &fixture.histograms;
            assert_eq!(1, h.count(OPEN_RESULT, EncryptionError::Success as i64));
            assert_eq!(0, h.count(OPEN_RESULT, EncryptionError::InvalidKey as i64));
            assert_eq!(
                1,
                h.count(READ_RESULT, EncryptionError::DecryptionFailed as i64)
            );
            assert_eq!(
                1,
                h.count(
                    "Enterprise.EncryptedCache.Read.DecryptionFailureReason",
                    DecryptionFailureReason::AeadOpenFailed as i64
                )
            );
            assert_eq!(
                1,
                h.count(
                    "Enterprise.EncryptedCache.Read.DecryptionFailureChunkIndex",
                    0
                )
            );
        }
    }

    #[test]
    fn overwrite_middle_of_chunk() {
        let fixture = Fixture::new();
        let mut file = fixture.create_encrypted();

        // Fill chunk 0 with 'A'.
        let data = vec![b'A'; CHUNK_DATA_SIZE];
        assert!(file.write(0, &data).is_some());

        // Overwrite the middle with 'B'.
        let update = bytes("BBBB");
        assert!(file.write(100, update).is_some());

        let buffer = read_into(&mut file, 0, CHUNK_DATA_SIZE).unwrap_for_test();
        let mut expected = data.clone();
        expected[100..100 + update.len()].copy_from_slice(update);
        assert_eq!(expected, buffer);
    }

    #[test]
    fn cross_chunk_write() {
        let fixture = Fixture::new();
        let mut file = fixture.create_encrypted();

        // Start at 4090 and write 20 bytes: 6 bytes in chunk 0 and 14 in chunk 1.
        let offset = CHUNK_DATA_SIZE as i64 - 6;
        let data = bytes("01234567890123456789");
        assert!(file.write(offset, data).is_some());
        assert_eq!(offset + data.len() as i64, file.get_length());

        let buffer = read_into(&mut file, offset, data.len()).unwrap_for_test();
        assert_eq!(data, buffer.as_slice());
    }

    #[test]
    fn large_sequential_write() {
        let fixture = Fixture::new();
        let mut file = fixture.create_encrypted();

        // 10 KB of data, which spans three chunks.
        let data_size = 10 * 1024;
        let data = pattern(data_size);
        assert!(file.write(0, &data).is_some());
        assert_eq!(data_size as i64, file.get_length());

        let buffer = read_into(&mut file, 0, data_size).unwrap_for_test();
        assert_eq!(data, buffer);
    }

    #[test]
    fn write_extends_file_handling_previous_chunk() {
        let fixture = Fixture::new();
        let mut file = fixture.create_encrypted();

        // Chunk 0 is small. Then chunk 1 is written at 4096, which leaves a gap
        // in chunk 0 that is zero-padded and encrypted again as "not last".
        let data0 = bytes("Chunk 0 Data");
        assert!(file.write(0, data0).is_some());
        let data1 = bytes("Chunk 1 Data");
        assert!(file.write(CHUNK_DATA_SIZE as i64, data1).is_some());

        // Chunk 0 reads back up to 4096 bytes, with zeros after the data.
        let buf0 = read_into(&mut file, 0, CHUNK_DATA_SIZE).unwrap_for_test();
        assert_eq!(data0, buf0.get(..data0.len()).unwrap_for_test());
        for (i, byte) in buf0.iter().enumerate().skip(data0.len()) {
            assert_eq!(0, *byte, "Byte at {i} should be 0");
        }

        let buf1 = read_into(&mut file, CHUNK_DATA_SIZE as i64, data1.len()).unwrap_for_test();
        assert_eq!(data1, buf1.as_slice());
    }

    #[test]
    fn deep_corruption_test() {
        let mut fixture = Fixture::new();
        let data = bytes("Integrity data check!");
        {
            let mut file = fixture.create_encrypted();
            assert!(file.write(0, data).is_some());
        }

        // Corrupt the header. The open fails.
        fixture.corrupt_byte(0);
        {
            let mut file = fixture.open_encrypted();
            let mut buf = vec![0u8; data.len()];
            assert!(file.read(0, &mut buf).is_none());
            assert_eq!(
                1,
                fixture
                    .histograms
                    .count(OPEN_RESULT, EncryptionError::InvalidHeader as i64)
            );
        }

        // Restore the file for the next check.
        let _ = std::fs::remove_file(fixture.path());
        {
            let mut file = fixture.create_encrypted();
            assert!(file.write(0, data).is_some());
        }

        // Corrupt a byte in the middle of the payload. The C++ test writes the
        // literal 48 + 5 here, which is a payload byte because the header is 40
        // bytes, so the literal is kept.
        let payload_offset = 48 + 5;
        fixture.corrupt_byte(payload_offset);
        fixture.histograms = Histograms::default();
        {
            let mut file = fixture.open_encrypted();
            let mut buf = vec![0u8; data.len()];
            assert!(file.read(0, &mut buf).is_none());
            let h = &fixture.histograms;
            assert_eq!(1, h.count(OPEN_RESULT, EncryptionError::Success as i64));
            assert_eq!(
                1,
                h.count(READ_RESULT, EncryptionError::DecryptionFailed as i64)
            );
            assert_eq!(
                1,
                h.count(
                    "Enterprise.EncryptedCache.Read.DecryptionFailureReason",
                    DecryptionFailureReason::AeadOpenFailed as i64
                )
            );
            assert_eq!(
                1,
                h.count(
                    "Enterprise.EncryptedCache.Read.DecryptionFailureChunkIndex",
                    0
                )
            );
        }
    }

    #[test]
    fn truncate() {
        let fixture = Fixture::new();
        let mut file = fixture.create_encrypted();

        let data = bytes("HelloForTruncation");
        assert!(file.write(0, data).is_some());
        assert_eq!(data.len() as i64, file.get_length());

        // Truncate to 0, then write again.
        assert!(file.set_length(0));
        assert_eq!(0, file.get_length());
        assert!(file.write(0, data).is_some());
        assert_eq!(data.len() as i64, file.get_length());

        // Truncate to the middle of chunk 0.
        assert!(file.set_length(5));
        assert_eq!(5, file.get_length());

        let buffer = read_into(&mut file, 0, 5).unwrap_for_test();
        assert_eq!(b"Hello", buffer.as_slice());
    }

    #[test]
    fn open_small_file() {
        let fixture = Fixture::new();
        // A file that is smaller than the header.
        std::fs::write(fixture.path(), vec![0xCCu8; HEADER_SIZE - 1]).unwrap_for_test();
        {
            let mut file = fixture.open_encrypted();
            let mut buf = [0u8; 10];
            // The read fails during initialization.
            assert!(file.read(0, &mut buf).is_none());
            assert_eq!(
                1,
                fixture
                    .histograms
                    .count(OPEN_RESULT, EncryptionError::InvalidHeader as i64)
            );
        }
    }

    #[test]
    fn truncate_large_file() {
        let fixture = Fixture::new();
        let mut file = fixture.create_encrypted();

        // Three chunks of data.
        let data_size = 3 * CHUNK_DATA_SIZE;
        let data = pattern(data_size);
        assert!(file.write(0, &data).is_some());
        assert_eq!(data_size as i64, file.get_length());

        // Truncate to 1.5 chunks.
        let new_len = CHUNK_DATA_SIZE + CHUNK_DATA_SIZE / 2;
        assert!(file.set_length(new_len as i64));
        assert_eq!(new_len as i64, file.get_length());

        let buffer = read_into(&mut file, 0, new_len).unwrap_for_test();
        assert_eq!(data.get(..new_len).unwrap_for_test(), buffer.as_slice());

        // Extend it back, and it is zero-padded.
        assert!(file.set_length(data_size as i64));
        let padded = read_into(&mut file, 0, data_size).unwrap_for_test();
        assert_eq!(
            data.get(..new_len).unwrap_for_test(),
            padded.get(..new_len).unwrap_for_test()
        );
        assert!(padded
            .get(new_len..)
            .unwrap_for_test()
            .iter()
            .all(|&b| b == 0));
    }

    #[test]
    fn set_length_extension() {
        let fixture = Fixture::new();
        let mut file = fixture.create_encrypted();

        let data = bytes("Hello, Extension Test!");
        assert!(file.write(0, data).is_some());

        // The data reads back before the extension.
        let check = read_into(&mut file, 0, data.len()).unwrap_for_test();
        assert_eq!(data, check.as_slice());

        // Extend the file with zeros. The partial chunk 0 is padded to the chunk
        // size, and new chunks are zeros. The extension is larger than 32 KB, so
        // the batching of the zeros is used.
        let new_len = CHUNK_DATA_SIZE as i64 + 33 * 1024 + 10;
        assert!(file.set_length(new_len));
        assert_eq!(new_len, file.get_length());

        let mut info = FileInfo::default();
        assert!(file.get_info(&mut info));
        assert_eq!(new_len, info.size);

        file = fixture.open_encrypted();
        assert_eq!(new_len, file.get_length());

        let start = read_into(&mut file, 0, data.len()).unwrap_for_test();
        assert_eq!(data, start.as_slice());

        let pad =
            read_into(&mut file, data.len() as i64, CHUNK_DATA_SIZE - data.len()).unwrap_for_test();
        assert!(pad.iter().all(|&b| b == 0));

        let chunk_1 = read_into(&mut file, CHUNK_DATA_SIZE as i64, 10).unwrap_for_test();
        assert!(chunk_1.iter().all(|&b| b == 0));

        let large_len = new_len + 35 * 1024;
        assert!(file.set_length(large_len));
        assert_eq!(large_len, file.get_length());

        let extension =
            read_into(&mut file, new_len, (large_len - new_len) as usize).unwrap_for_test();
        assert!(extension.iter().all(|&b| b == 0));
    }

    #[test]
    fn sparse_writes() {
        let fixture = Fixture::new();
        let mut file = fixture.create_encrypted();

        let data = bytes("Chunk1Data");
        assert!(file.write(CHUNK_DATA_SIZE as i64, data).is_some());
        assert_eq!((CHUNK_DATA_SIZE + data.len()) as i64, file.get_length());

        // The gap reads as zeros.
        let zeros = read_into(&mut file, 0, CHUNK_DATA_SIZE).unwrap_for_test();
        assert_eq!(CHUNK_DATA_SIZE, zeros.len());
        assert!(zeros.iter().all(|&b| b == 0));

        let buffer = read_into(&mut file, CHUNK_DATA_SIZE as i64, data.len()).unwrap_for_test();
        assert_eq!(data, buffer.as_slice());
    }

    #[test]
    fn read_past_eof_far() {
        let fixture = Fixture::new();
        let mut file = fixture.create_encrypted();
        assert!(file.write(0, bytes("Testing data!")).is_some());

        let mut buffer = [0u8; 10];
        assert_eq!(
            Some(0),
            file.read(CHUNK_DATA_SIZE as i64 + 100, &mut buffer)
        );
        assert_eq!(
            0,
            fixture
                .histograms
                .total("Enterprise.EncryptedCache.Read.DecryptionFailureReason")
        );
    }

    #[test]
    fn overread_past_eof_returns_short_read() {
        let fixture = Fixture::new();
        let mut file = fixture.create_encrypted();
        let data = vec![b'X'; 5000];
        assert!(file.write(0, &data).is_some());

        let mut buffer = vec![0u8; 64 * 1024];
        assert_eq!(Some(5000), file.read(0, &mut buffer));
        assert_eq!(
            0,
            fixture
                .histograms
                .total("Enterprise.EncryptedCache.Read.DecryptionFailureReason")
        );
    }

    #[test]
    fn ciphertext_too_short() {
        let fixture = Fixture::new();
        let data = bytes("Testing data!");
        {
            let mut file = fixture.create_encrypted();
            assert!(file.write(0, data).is_some());
        }
        // Cut the file to 50 bytes: two bytes of payload, which is too short for
        // an auth tag.
        OpenOptions::new()
            .write(true)
            .open(fixture.path())
            .and_then(|f| f.set_len(50))
            .unwrap_for_test();

        let mut file = fixture.open_encrypted();
        let mut buffer = vec![0u8; data.len()];
        assert!(file.read(0, &mut buffer).is_none());
        let h = &fixture.histograms;
        assert_eq!(
            1,
            h.count(READ_RESULT, EncryptionError::DecryptionFailed as i64)
        );
        assert_eq!(
            1,
            h.count(
                "Enterprise.EncryptedCache.Read.DecryptionFailureReason",
                DecryptionFailureReason::CiphertextTooShort as i64
            )
        );
        assert_eq!(
            1,
            h.count(
                "Enterprise.EncryptedCache.Read.DecryptionFailureChunkIndex",
                0
            )
        );
    }

    #[test]
    fn underlying_read_error() {
        let fixture = Fixture::new();
        let fail_read = Rc::new(Cell::new(false));
        let mut file = fixture.encrypted_with_mock(Rc::clone(&fail_read));

        let data = bytes("Some test content!");
        assert!(file.write(0, data).is_some());

        fail_read.set(true);
        let mut buffer = vec![0u8; data.len()];
        assert!(file.read(0, &mut buffer).is_none());
        let h = &fixture.histograms;
        assert_eq!(
            1,
            h.count(READ_RESULT, EncryptionError::DecryptionFailed as i64)
        );
        assert_eq!(
            1,
            h.count(
                "Enterprise.EncryptedCache.Read.DecryptionFailureReason",
                DecryptionFailureReason::UnderlyingReadFailed as i64
            )
        );
        assert_eq!(
            1,
            h.count(
                "Enterprise.EncryptedCache.Read.DecryptionFailureChunkIndex",
                0
            )
        );
    }

    #[test]
    fn write_path_decryption_failure() {
        let fixture = Fixture::new();
        let data = bytes("Integrity data check!");
        {
            let mut file = fixture.create_encrypted();
            assert!(file.write(0, data).is_some());
        }
        fixture.corrupt_byte(HEADER_SIZE as u64 + 5);

        let mut file = fixture.open_encrypted();
        assert!(file.write(5, bytes("overwrite")).is_none());
        let h = &fixture.histograms;
        assert_eq!(
            1,
            h.count(
                "Enterprise.EncryptedCache.Write.DecryptionFailureReason",
                DecryptionFailureReason::AeadOpenFailed as i64
            )
        );
        assert_eq!(
            1,
            h.count(
                "Enterprise.EncryptedCache.Write.DecryptionFailureChunkIndex",
                0
            )
        );
    }

    #[test]
    fn truncate_path_decryption_failure() {
        let fixture = Fixture::new();
        let data = bytes("Integrity data check!");
        {
            let mut file = fixture.create_encrypted();
            assert!(file.write(0, data).is_some());
        }
        fixture.corrupt_byte(HEADER_SIZE as u64 + 5);

        let mut file = fixture.open_encrypted();
        assert!(!file.set_length(5));
        let h = &fixture.histograms;
        assert_eq!(
            1,
            h.count(
                "Enterprise.EncryptedCache.Truncate.DecryptionFailureReason",
                DecryptionFailureReason::AeadOpenFailed as i64
            )
        );
        assert_eq!(
            1,
            h.count(
                "Enterprise.EncryptedCache.Truncate.DecryptionFailureChunkIndex",
                0
            )
        );
    }
}
