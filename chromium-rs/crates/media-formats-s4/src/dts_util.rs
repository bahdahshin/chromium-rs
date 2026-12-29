// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/dts/dts_util.h` and `dts_util.cc`.
//!
//! The C++ `base::span` arguments are slices here. The C++ logging calls
//! (`DVLOG`) are not ported.

use media_base_s2::audio_codecs::AudioCodec;
use media_base_s6::bit_reader::BitReader;

const DTS_CORE_SYNC_WORD: u32 = 0x7ffe_8001;
const DTS_CORE_HEADER_SIZE_IN_BYTES: usize = 15;

/// `kSampleRateCore`: the sample rate of each `SFREQ` code, 0 if invalid.
const SAMPLE_RATE_CORE: [usize; 16] = [
    0, 8000, 16000, 32000, 0, 0, 11025, 22050, 44100, 0, 0, 12000, 24000, 48000, 0, 0,
];

const DTS_SAMPLES_PER_FRAME: usize = 512;
const DTSXP2_SAMPLES_PER_FRAME: usize = 1024;

/// The IEC 61937-5 header of a DTS-CA frame.
const DTS_CA_HEADER: [u8; 8] = [0x72, 0xF8, 0x1F, 0x4E, 0x0B, 0x00, 0x00, 0x20];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Header {
    frame_size: usize,
    sample_count: i32,
}

/// `ParseHeader`: parses a DTS core header at the start of `data`.
fn parse_header(data: &[u8]) -> Option<Header> {
    if data.is_empty() || data.len() < DTS_CORE_HEADER_SIZE_IN_BYTES {
        return None;
    }

    let mut reader = BitReader::new(data);

    // Read and validate Sync word.
    let mut sync_word: u32 = 0;
    if !reader.read_bits(32, &mut sync_word) || sync_word != DTS_CORE_SYNC_WORD {
        return None;
    }

    let mut fsize: u16 = 0;
    let mut ext_audio: u8 = 0;
    let mut ext_audio_id: u8 = 0;
    let mut nblks: u8 = 0;
    let mut sfreq: u8 = 0;

    // Skip ftype(1-bit) + DeficitSample Count(5-bits) + CRC Present Flag(1-bit)
    let success = reader.skip_bits(7)
        && reader.read_bits(7, &mut nblks)
        && reader.read_bits(14, &mut fsize)
        && reader.skip_bits(6)  // Skip AMODE
        && reader.read_bits(4, &mut sfreq)
        && reader.skip_bits(10) // Skip: RATE, FixedBit, DNYF, TIMEF, AUSX, HDCD
        && reader.read_bits(3, &mut ext_audio_id)
        && reader.read_bits(1, &mut ext_audio);
    if !success {
        return None;
    }

    // Invalid values of FSIZE are 0-94.
    if fsize < 95 {
        return None;
    }
    // Valid values of nblks are 5-127.
    if !(5..=127).contains(&nblks) {
        return None;
    }
    // A table value of 0 indicates an invalid sample rate. `sfreq` is 4 bits,
    // so the table lookup is always in range.
    if SAMPLE_RATE_CORE
        .get(usize::from(sfreq))
        .copied()
        .unwrap_or(0)
        == 0
    {
        return None;
    }

    // Extended audio may modify the sample count and rate.
    let is_core_x96 = ext_audio != 0 && ext_audio_id == 2;

    // Framesize is FSIZE + 1.
    let frame_size = usize::from(fsize) + 1;

    // Use nblks to compute the frame duration, a.k.a. the number of PCM samples
    // per channel in the current DTS frame in the buffer.
    let mut sample_count = (i32::from(nblks) + 1) * 32;
    if is_core_x96 {
        sample_count <<= 1;
    }

    Some(Header {
        frame_size,
        sample_count,
    })
}

/// `MatchSyncWord`: whether the first four bytes of `data` are `sync_word`.
/// `data` must hold at least four bytes; the caller checks that.
fn match_sync_word(data: &[u8], sync_word: u32) -> bool {
    let bytes = sync_word.to_be_bytes();
    data.len() >= 4 && data[..4] == bytes
}

/// `FindNextSyncWord`: searches `buffer` for the next sync word and returns the
/// buffer from there on, or an empty slice if there is none.
fn find_next_sync_word(buffer: &[u8], sync_word: u32) -> &[u8] {
    if buffer.len() < 4 {
        return &[];
    }
    let first_sync_byte = (sync_word >> 24) as u8;

    let mut i = 0usize;
    while i <= buffer.len() - 4 {
        if buffer[i] == first_sync_byte && match_sync_word(&buffer[i..], sync_word) {
            return &buffer[i..];
        }
        let search = &buffer[i + 1..];
        match search.iter().position(|&b| b == first_sync_byte) {
            None => break,
            Some(pos) => i = pos + i + 1,
        }
    }
    &[]
}

/// Returns the total number of audio samples in the given buffer, which could
/// contain several complete DTS frames.
///
/// The `dts_codec_type` is for the future sample count support of DTS-HD and
/// DTS:X bitstreams.
pub fn parse_total_sample_count(buffer_span: &[u8], dts_codec_type: AudioCodec) -> i32 {
    if buffer_span.is_empty() {
        return 0;
    }

    let (sync_word, header_size): (u32, usize) = match dts_codec_type {
        AudioCodec::Dts => (DTS_CORE_SYNC_WORD, DTS_CORE_HEADER_SIZE_IN_BYTES),
        _ => (0, 0),
    };

    if buffer_span.len() < header_size {
        return 0;
    }

    let mut buffer_span = buffer_span;
    let mut total_sample_count: i32 = 0;
    while buffer_span.len() > header_size {
        let sync_span = find_next_sync_word(buffer_span, sync_word);
        if sync_span.is_empty() || sync_span.len() < header_size {
            break;
        }
        buffer_span = sync_span;

        match parse_header(buffer_span) {
            Some(header) if header.frame_size > 0 && header.sample_count > 0 => {
                if header.frame_size > buffer_span.len() {
                    // Incomplete frame.
                    break;
                }
                total_sample_count = total_sample_count.saturating_add(header.sample_count);
                buffer_span = &buffer_span[header.frame_size..];
            }
            _ => {
                // Invalid frame: skip 1 byte to find the next sync word.
                buffer_span = &buffer_span[1..];
            }
        }
    }
    total_sample_count
}

/// Encapsulates a single DTS audio frame with IEC 61937 encapsulation, so that
/// the IEC 61937 frame can pass through to an audio sink (HDMI/SPDIF).
///
/// Returns the size of the IEC 61937 frame, or 0 if the input does not fit or
/// the codec is not supported. The bytes of `output` after the frame are set
/// to zero.
pub fn wrap_dts_with_iec61937(input: &[u8], output: &mut [u8], dts_codec_type: AudioCodec) -> i32 {
    if dts_codec_type == AudioCodec::Dts {
        // IEC 61937 frame for DTS-CA (IEC 61937-5) is defined as
        // 2 bytes per sample * 2 channel * 512 samples per frame.
        const DTS_FRAME_SIZE: usize = 2 * 2 * DTS_SAMPLES_PER_FRAME;

        // Output bytes: header + data + optional 2-byte alignment.
        let mut output_bytes = DTS_CA_HEADER.len() + input.len();
        if output_bytes & 1 != 0 {
            output_bytes += 1;
        }

        // Header + input data must fit in the output buffer, limited to one DTS
        // frame.
        if input.len() > DTS_FRAME_SIZE - DTS_CA_HEADER.len() || output_bytes > output.len() {
            return 0;
        }

        // Copy the header to the output buffer.
        let Some((output_header, output_rem)) = output.split_first_chunk_mut::<8>() else {
            return 0;
        };
        output_header.copy_from_slice(&DTS_CA_HEADER);

        // Perform a 16-bit byte swap while copying from input to output. If the
        // input buffer is not even-sized, the last byte is dropped.
        let byte_pairs = input.len() / 2;
        let Some((output_data, output_padding)) = output_rem.split_at_mut_checked(byte_pairs * 2)
        else {
            return 0;
        };
        for (dst, src) in output_data.chunks_exact_mut(2).zip(input.chunks_exact(2)) {
            dst[0] = src[1];
            dst[1] = src[0];
        }

        // Zero fill the remaining output buffer.
        output_padding.fill(0);

        return DTS_FRAME_SIZE as i32;
    }

    // DTSXP2 is `NOTIMPLEMENTED()` in the C++ code, which only logs. It returns 0.
    0
}

/// Returns the number of audio samples per DTS audio frame, or 0 for codecs
/// that are not DTS.
pub fn get_dts_samples_per_frame(dts_codec_type: AudioCodec) -> i32 {
    match dts_codec_type {
        AudioCodec::Dts => DTS_SAMPLES_PER_FRAME as i32,
        AudioCodec::DtsXp2 => DTSXP2_SAMPLES_PER_FRAME as i32,
        _ => 0,
    }
}

#[cfg(test)]
#[path = "dts_util_tests.rs"]
mod tests;
