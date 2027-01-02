// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/cdm/cenc_decryptor.h` and `.cc`.
//!
//! `DecryptCencBuffer` implements the `cenc` AES-CTR scheme. The AES-CTR
//! primitive is the trait [`Primitives`] of `crypto-s1`: the caller supplies
//! it, as the other ports of this workspace do. The C++ returns a
//! `scoped_refptr<DecoderBuffer>`, which is an owned [`DecoderBuffer`] here.

use crypto_s1::aes_ctr::{self, COUNTER_SIZE};
use crypto_s1::primitives::Primitives;
use media_base_s2::encryption_scheme::EncryptionScheme;
use media_base_s3::subsample_entry::{verify_subsamples_match_size, SubsampleEntry};
use media_base_s5::decoder_buffer::DecoderBuffer;

/// `kRequiredKeyBytes` of the C++ file: the key size of AES-CTR-128.
const REQUIRED_KEY_BYTES: usize = 16;

/// `ClearBytesBufferSel` of the C++ file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ClearBytesBufferSel {
    /// The source contains the clear bytes, which are skipped.
    SrcContainsClearBytes,
    /// The destination contains the clear bytes, which are skipped.
    DstContainsClearBytes,
}

/// `CopySubsamples` of the C++ file. Copies the cypher bytes of `subsamples`
/// from `src` to `dst`. With `SrcContainsClearBytes`, `src` holds the clear
/// bytes too, and they are skipped: this gathers the protected data. With
/// `DstContainsClearBytes`, the clear bytes of `dst` are skipped: this puts the
/// decrypted bytes back in place.
///
/// Returns `false` if a subsample reaches past the end of `src` or `dst`. The
/// callers have checked the sizes already, so that does not happen for input
/// that passed `verify_subsamples_match_size`.
fn copy_subsamples(
    subsamples: &[SubsampleEntry],
    sel: ClearBytesBufferSel,
    src: &[u8],
    dst: &mut [u8],
) -> bool {
    let mut src_i = 0usize;
    let mut dst_i = 0usize;
    for subsample in subsamples {
        let clear = subsample.clear_bytes as usize;
        let cypher = subsample.cypher_bytes as usize;
        if sel == ClearBytesBufferSel::SrcContainsClearBytes {
            src_i = src_i.saturating_add(clear);
        } else {
            dst_i = dst_i.saturating_add(clear);
        }
        let (Some(src_end), Some(dst_end)) = (src_i.checked_add(cypher), dst_i.checked_add(cypher))
        else {
            return false;
        };
        let (Some(src_view), Some(dst_view)) =
            (src.get(src_i..src_end), dst.get_mut(dst_i..dst_end))
        else {
            return false;
        };
        dst_view.copy_from_slice(src_view);
        src_i = src_end;
        dst_i = dst_end;
    }
    true
}

/// `media::DecryptCencBuffer`: decrypts `input` with `key`, using the IV and
/// the subsamples of its decrypt config. `key` must be 128 bits.
///
/// Returns `None` if the key is not 16 bytes, if the IV is not 16 bytes, or if
/// the subsample sizes do not add up to the size of the buffer.
///
/// # Panics
///
/// Panics if `input` is empty, or if it has no decrypt config (the C++ `CHECK`s).
/// In debug builds, panics if the encryption scheme is not `cenc`.
#[must_use]
pub fn decrypt_cenc_buffer(
    primitives: &dyn Primitives,
    input: &DecoderBuffer,
    key: &[u8],
) -> Option<DecoderBuffer> {
    let sample = input.subspan(0, input.size());
    assert!(!sample.is_empty(), "No data to decrypt.");
    assert!(
        input.decrypt_config().is_some(),
        "No need to call Decrypt() on unencrypted buffer."
    );
    let decrypt_config = input.decrypt_config()?;
    debug_assert_eq!(EncryptionScheme::Cenc, decrypt_config.encryption_scheme());

    if key.len() != REQUIRED_KEY_BYTES {
        return None;
    }
    let Ok(iv) = <[u8; COUNTER_SIZE]>::try_from(decrypt_config.iv()) else {
        return None;
    };

    let subsamples = decrypt_config.subsamples();
    if subsamples.is_empty() {
        let mut decrypted = vec![0u8; sample.len()];
        aes_ctr::decrypt(primitives, key, &iv, sample, &mut decrypted);
        let mut output = DecoderBuffer::from_array(decrypted);
        output.copy_metadata_clear_buffer_from(input);
        return Some(output);
    }

    if !verify_subsamples_match_size(subsamples, sample.len()) {
        return None;
    }

    // The sizes were checked above, so the sum fits in `usize`.
    let total_encrypted_size = subsamples.iter().fold(0usize, |total, s| {
        total.saturating_add(s.cypher_bytes as usize)
    });

    // No need to decrypt if there is no encrypted data.
    if total_encrypted_size == 0 {
        let mut output = DecoderBuffer::copy_from(sample);
        output.copy_metadata_clear_buffer_from(input);
        return Some(output);
    }

    // The encrypted portions of all subsamples form one contiguous block. Copy
    // them out, decrypt them, and copy the decrypted bytes back over the
    // encrypted bytes of a copy of the sample.
    let mut encrypted = vec![0u8; total_encrypted_size];
    let mut decrypted = vec![0u8; total_encrypted_size];
    if !copy_subsamples(
        subsamples,
        ClearBytesBufferSel::SrcContainsClearBytes,
        sample,
        &mut encrypted,
    ) {
        return None;
    }
    aes_ctr::decrypt(primitives, key, &iv, &encrypted, &mut decrypted);
    let mut output_data = sample.to_vec();
    if !copy_subsamples(
        subsamples,
        ClearBytesBufferSel::DstContainsClearBytes,
        &decrypted,
        &mut output_data,
    ) {
        return None;
    }
    let mut output = DecoderBuffer::from_array(output_data);
    output.copy_metadata_clear_buffer_from(input);
    Some(output)
}

#[cfg(test)]
#[path = "cenc_decryptor_tests.rs"]
mod tests;
