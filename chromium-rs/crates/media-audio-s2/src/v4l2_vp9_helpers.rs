// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gpu/v4l2/v4l2_vp9_helpers.h` and `.cc`.
//!
//! The C++ `LOG(ERROR)` calls are left out. Each failure returns `false` as
//! the C++ does.

use media_base_s5::decoder_buffer::DecoderBuffer;

/// Creates the superframe index from `frame_sizes`. The frame sizes are stored
/// in the same number of bytes, which is the number of bytes of the largest
/// frame size. See VP9 Spec Annex B. Fewer than two frames give an empty index.
fn create_super_frame_index(frame_sizes: &[u32]) -> Vec<u8> {
    if frame_sizes.len() < 2 {
        return Vec::new();
    }

    // Computes the bytes of the maximum frame size.
    let max_frame_size = frame_sizes.iter().copied().max().unwrap_or(0);
    let mut bytes_per_framesize: u8 = 1;
    let mut mask: u32 = 0xff;
    while bytes_per_framesize <= 4 {
        if max_frame_size < mask {
            break;
        }
        mask <<= 8;
        mask |= 0xff;
        bytes_per_framesize += 1;
    }

    // `frame_sizes.len() - 1` is at most 2 here, as the caller allows three
    // spatial layers at most.
    let frame_count_bits = u8::try_from(frame_sizes.len() - 1).unwrap_or(0);
    let superframe_header: u8 = 0xc0 | frame_count_bits | ((bytes_per_framesize - 1) << 3);
    let mut superframe_index =
        Vec::with_capacity(2 + bytes_per_framesize as usize * frame_sizes.len());
    superframe_index.push(superframe_header);
    for &size in frame_sizes {
        for i in 0..bytes_per_framesize {
            // A shift of 32 or more gives 0.
            let byte = size.checked_shr(8 * u32::from(i)).unwrap_or(0);
            superframe_index.push(byte as u8);
        }
    }
    superframe_index.push(superframe_header);
    superframe_index
}

/// Overwrites show_frame of each frame. It is set to 1 for the top spatial layer
/// or otherwise 0.
fn overwrite_show_frame(frame_data: &mut [u8], frame_sizes: &[u32]) -> bool {
    let sum_frame_size: usize = frame_sizes.iter().map(|&s| s as usize).sum();
    if frame_data.len() != sum_frame_size {
        return false;
    }

    let mut offset: usize = 0;
    for (i, &frame_size) in frame_sizes.iter().enumerate() {
        let frame_size = frame_size as usize;
        if frame_size == 0 {
            return false;
        }

        let Some(frame) = frame_data.get_mut(offset..offset + frame_size) else {
            return false;
        };
        let Some((header, rest)) = frame.split_first_mut() else {
            return false;
        };

        // See VP9 Spec Annex B.
        let frame_marker = *header >> 6;
        if frame_marker != 0b10 {
            return false;
        }
        let profile = (*header >> 4) & 0b11;
        if profile == 3 {
            return false;
        }

        let show_existing_frame = (*header >> 3) & 1 != 0;
        let show_frame = i == frame_sizes.len() - 1;
        if show_existing_frame {
            let Some(second_byte) = rest.first_mut() else {
                return false;
            };
            let bit: u8 = 6;
            if show_frame {
                *second_byte |= 1u8 << bit;
            } else {
                *second_byte &= !(1u8 << bit);
            }
        } else {
            let bit: u8 = 1;
            if show_frame {
                *header |= 1u8 << bit;
            } else {
                *header &= !(1u8 << bit);
            }
        }

        offset += frame_size;
    }

    true
}

/// `DecoderBuffer` contains a superframe in a VP9 k-SVC stream, but no
/// superframe index. This builds the superframe index from the side data of
/// `buffer`, which holds the sizes of the frames in the superframe.
/// `buffer` is replaced with a new `DecoderBuffer`, where the superframe index
/// is appended to the data. Besides, show_frame in the new `DecoderBuffer` is
/// overwritten so that show_frame is one only in the top spatial layer.
/// Returns false, and leaves `buffer` as it was, when the data does not match.
/// See go/VP9-k-SVC-Decoing-VAAPI for detail.
pub fn append_vp9_super_frame_index(buffer: &mut DecoderBuffer) -> bool {
    let Some(side_data) = buffer.side_data() else {
        debug_assert!(false, "DCHECK(buffer->side_data())");
        return false;
    };
    let frame_sizes: Vec<u32> = side_data.spatial_layers.clone();
    debug_assert!(!frame_sizes.is_empty());

    if frame_sizes.len() > 3 {
        // The maximum number of spatial layers in VP9 is three.
        return false;
    }

    let superframe_index = create_super_frame_index(&frame_sizes);
    let data_size = buffer.size();
    let mut vp9_superframe = Vec::with_capacity(data_size + superframe_index.len());
    vp9_superframe.extend_from_slice(buffer.first(data_size));
    vp9_superframe.extend_from_slice(&superframe_index);

    let Some(frame_data) = vp9_superframe.get_mut(..data_size) else {
        return false;
    };
    if !overwrite_show_frame(frame_data, &frame_sizes) {
        return false;
    }

    *buffer = DecoderBuffer::from_array(vp9_superframe);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use media_base_s5::decoder_buffer::DecoderBuffer;

    fn append_side_data(decoder_buffer: &mut DecoderBuffer, frame_sizes: &[u32]) {
        decoder_buffer.writable_side_data().spatial_layers = frame_sizes.to_vec();
    }

    // Checks superframe index size is expected.
    #[test]
    fn check_super_frame_index_size() {
        const FRAME_SIZES: [u32; 4] = [
            0x10,       // 1 byte
            0x1020,     // 2 byte
            0x010203,   // 3 byte
            0x01020304, // 4 byte
        ];
        const NUM_FRAMES: usize = FRAME_SIZES.len();

        for mask in 1..(1usize << NUM_FRAMES) - 1 {
            let mut buffer_size: usize = 0;
            let mut expected_bytes_per_framesize: usize = 0;
            let mut frame_sizes: Vec<u32> = Vec::new();
            for (i, &frame_size) in FRAME_SIZES.iter().enumerate() {
                if mask & (1 << i) == 0 {
                    continue;
                }
                frame_sizes.push(frame_size);
                buffer_size += frame_size as usize;
                expected_bytes_per_framesize = i + 1;
            }

            // Since we don't care the buffer content, the buffer is zero except
            // VP9 frame marker.
            let mut tmp_buffer = vec![0u8; buffer_size];
            let mut offset = 0;
            for &frame_size in &frame_sizes {
                if let Some(header) = tmp_buffer.get_mut(offset) {
                    *header = 0x8f;
                }
                offset += frame_size as usize;
            }

            let mut decoder_buffer = DecoderBuffer::copy_from(&tmp_buffer);
            append_side_data(&mut decoder_buffer, &frame_sizes);
            assert!(append_vp9_super_frame_index(&mut decoder_buffer));

            if frame_sizes.len() == 1 {
                assert_eq!(decoder_buffer.size(), buffer_size);
                continue;
            }
            assert!(decoder_buffer.size() > buffer_size);
            let superframe_index_size = decoder_buffer.size() - buffer_size;
            assert_eq!(
                superframe_index_size,
                2 + expected_bytes_per_framesize * frame_sizes.len()
            );
        }
    }

    #[test]
    fn overwrite_show_frame_oob_repro() {
        // Repro case from b/497431705:
        // buffer->size() = 12, spatial_layers = [16, 0]
        const BUFFER_SIZE: usize = 12;
        let mut tmp_buffer = vec![0u8; BUFFER_SIZE];
        // Set first byte to pass header checks: marker=0b10, profile=0,
        // show_existing=1
        tmp_buffer[0] = 0x88;
        let mut decoder_buffer = DecoderBuffer::copy_from(&tmp_buffer);
        let frame_sizes = vec![16u32, 0];
        append_side_data(&mut decoder_buffer, &frame_sizes);

        // This should fail because the sum of frame_sizes (16) exceeds the
        // original buffer size (12), or because a frame size is 0.
        assert!(!append_vp9_super_frame_index(&mut decoder_buffer));
        assert_eq!(decoder_buffer.size(), BUFFER_SIZE);
    }

    #[test]
    fn index_bytes_for_two_frames() {
        // Two frames of one byte size each: header, sizes, header.
        let index = create_super_frame_index(&[0x10, 0x20]);
        assert_eq!(index, vec![0xc0 | 1, 0x10, 0x20, 0xc0 | 1]);
        // A 2-byte size sets bytes_per_framesize to 2: (2 - 1) << 3.
        let index = create_super_frame_index(&[0x1020, 0x10]);
        assert_eq!(
            index,
            vec![
                0xc0 | 1 | (1 << 3),
                0x20,
                0x10,
                0x10,
                0x00,
                0xc0 | 1 | (1 << 3)
            ]
        );
    }
}
