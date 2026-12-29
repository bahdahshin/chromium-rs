// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The C++ tests of `ui/base/resource/resource_bundle_unittest.cc` that read
//! data packs.
//!
//! The packs are the byte arrays of `ui/base/resource/data_pack_literal.cc`, in
//! the version 4 and version 5 layouts that [`parse_pack`] reads, and the packs
//! the tests write with [`write_pack`] use the version 5 layout. The Brotli and
//! gzip streams of the fixtures are recognised by [`known_stream_plaintext`]:
//! that is a fake of the codec, not a decoder. The zstd frames of the fixtures
//! are decoded from their raw blocks by [`decode_zstd_raw_frame`]. The PNG
//! images are fake too: [`fake_png`] has the chunks and the size that the
//! decoder reads, but no pixels.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use super::*;
use ui_base_s1::resource_scale_factor::{
    get_supported_resource_scale_factor, set_supported_resource_scale_factors,
};
use ui_gfx_s1::services::{set_image_resizer, ImageResizer};

/// The files that the tests make, by path. A pack loaded from a path reads
/// its bytes from here. Missing paths fail, as a missing file does.
#[derive(Clone, Default)]
struct FakeFiles(Rc<RefCell<BTreeMap<PathBuf, Vec<u8>>>>);

impl FakeFiles {
    fn write(&self, path: &str, bytes: Vec<u8>) {
        self.0.borrow_mut().insert(PathBuf::from(path), bytes);
    }
}

/// A pack that the tests generated: its entries by id.
struct GeneratedPack {
    scale_factor: ResourceScaleFactor,
    encoding: TextEncodingType,
    entries: BTreeMap<u16, Vec<u8>>,
}

impl ResourceHandle for GeneratedPack {
    fn get_resource_scale_factor(&self) -> ResourceScaleFactor {
        self.scale_factor
    }

    fn has_resource(&self, resource_id: u16) -> bool {
        self.entries.contains_key(&resource_id)
    }

    fn get_string_view(&self, resource_id: u16) -> Option<&[u8]> {
        self.entries.get(&resource_id).map(Vec::as_slice)
    }

    fn get_static_memory(&self, resource_id: u16) -> Option<&[u8]> {
        self.get_string_view(resource_id)
    }

    fn get_text_encoding_type(&self) -> TextEncodingType {
        self.encoding
    }
}

/// Writes a pack in the version 5 layout that `DataPack::WritePack` writes:
/// the header (version, encoding, count, no aliases), the index with a
/// sentinel entry for the end, then the data in id order. `encoding` is 0 for
/// binary, 1 for UTF-8 and 2 for UTF-16.
fn write_pack(encoding: u8, entries: &[(u16, &[u8])]) -> Vec<u8> {
    let mut sorted: Vec<(u16, &[u8])> = entries.to_vec();
    sorted.sort_by_key(|(id, _)| *id);
    let header_and_index = 12 + (sorted.len() + 1) * 6;
    let mut index = Vec::new();
    let mut data = Vec::new();
    for (id, bytes) in &sorted {
        let offset = header_and_index + data.len();
        index.extend(id.to_le_bytes());
        index.extend((offset as u32).to_le_bytes());
        data.extend_from_slice(bytes);
    }
    let end = (header_and_index + data.len()) as u32;
    index.extend([0, 0]);
    index.extend(end.to_le_bytes());
    let mut out = 5u32.to_le_bytes().to_vec();
    out.extend([encoding, 0, 0, 0]);
    out.extend((sorted.len() as u16).to_le_bytes());
    out.extend([0, 0]);
    out.extend(index);
    out.extend(data);
    out
}

/// Reads a pack in the version 4 or version 5 layout, as `DataPack` does for
/// the packs of these tests. The header gives the count, then the index
/// entries (id and absolute offset) follow, and the last entry holds the end
/// of the data. Damaged input is an error.
fn parse_pack(
    buffer: &[u8],
    scale_factor: ResourceScaleFactor,
) -> Result<GeneratedPack, DataPackError> {
    let error = |message: &str| DataPackError {
        message: message.to_string(),
    };
    let u16_at = |at: usize| -> Option<u16> {
        Some(u16::from_le_bytes(buffer.get(at..at + 2)?.try_into().ok()?))
    };
    let u32_at = |at: usize| -> Option<u32> {
        Some(u32::from_le_bytes(buffer.get(at..at + 4)?.try_into().ok()?))
    };
    let version = u32_at(0).ok_or_else(|| error("no version"))?;
    let (encoding_byte, count, header_len) = match version {
        4 => (
            *buffer.get(8).ok_or_else(|| error("no encoding"))?,
            u32_at(4).ok_or_else(|| error("no count"))? as usize,
            9,
        ),
        5 => (
            *buffer.get(4).ok_or_else(|| error("no encoding"))?,
            u16_at(8).ok_or_else(|| error("no count"))? as usize,
            12,
        ),
        _ => return Err(error("unknown version")),
    };
    let encoding = match encoding_byte {
        0 => TextEncodingType::Binary,
        1 => TextEncodingType::Utf8,
        2 => TextEncodingType::Utf16,
        _ => return Err(error("unknown encoding")),
    };
    let mut ids = Vec::with_capacity(count);
    let mut offsets = Vec::with_capacity(count + 1);
    for i in 0..=count {
        let at = header_len + i * 6;
        let id = u16_at(at).ok_or_else(|| error("truncated index"))?;
        let offset = u32_at(at + 2).ok_or_else(|| error("truncated index"))? as usize;
        if i < count {
            ids.push(id);
        }
        offsets.push(offset);
    }
    let mut entries = BTreeMap::new();
    for (i, id) in ids.into_iter().enumerate() {
        let (start, end) = (offsets[i], offsets[i + 1]);
        if start > end || end > buffer.len() {
            return Err(error("entry outside the file"));
        }
        entries.insert(id, buffer[start..end].to_vec());
    }
    Ok(GeneratedPack {
        scale_factor,
        encoding,
        entries,
    })
}

/// Loads packs from [`FakeFiles`] and from buffers.
struct GeneratedLoader {
    files: FakeFiles,
}

impl DataPackLoader for GeneratedLoader {
    fn load_from_path(
        &self,
        path: &Path,
        scale_factor: ResourceScaleFactor,
    ) -> Result<Box<dyn ResourceHandle>, DataPackError> {
        let files = self.files.0.borrow();
        let Some(bytes) = files.get(path) else {
            return Err(DataPackError {
                message: format!("no file at {}", path.display()),
            });
        };
        Ok(Box::new(parse_pack(bytes, scale_factor)?))
    }

    fn load_from_buffer(
        &self,
        buffer: &[u8],
        scale_factor: ResourceScaleFactor,
    ) -> Result<Box<dyn ResourceHandle>, DataPackError> {
        Ok(Box::new(parse_pack(buffer, scale_factor)?))
    }

    fn load_from_file_region(
        &self,
        _file: File,
        _region: FileRegion,
        _scale_factor: ResourceScaleFactor,
    ) -> Result<Box<dyn ResourceHandle>, DataPackError> {
        Err(DataPackError {
            message: "no file regions in tests".to_string(),
        })
    }
}

/// The signature of a PNG file.
const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', 13, 10, 26, 10];

/// The custom chunk that GRIT adds for a 1x image used at a larger scale.
const PNG_SCALE_CHUNK: [u8; 12] = [0, 0, 0, 0, b'c', b's', b'C', b'l', 0xc1, 0x30, 0x60, 0x4d];

/// A PNG of `edge` by `edge` pixels, for the fake decoder: the signature, the
/// IHDR chunk with the size, a 12-byte metadata chunk, `custom_chunk`, and an
/// IDAT chunk. The pixels are not written.
fn fake_png(edge: u32, custom_chunk: &[u8]) -> Vec<u8> {
    let mut out = PNG_MAGIC.to_vec();
    out.extend(13u32.to_be_bytes());
    out.extend(b"IHDR");
    out.extend(edge.to_be_bytes());
    out.extend(edge.to_be_bytes());
    out.extend([8, 6, 0, 0, 0]);
    out.extend([0, 0, 0, 0]);
    out.extend([0, 0, 0, 0]);
    out.extend(b"gAMA");
    out.extend([0; 4]);
    out.extend_from_slice(custom_chunk);
    out.extend([0, 0, 0, 0]);
    out.extend(b"IDAT");
    out.extend([0; 4]);
    out
}

/// The number after `"key": ` in a JSON text, if there is one.
fn json_number(data: &[u8], key: &str) -> Option<i32> {
    let text = std::str::from_utf8(data).ok()?;
    let start = text.find(&format!("\"{key}\": "))? + key.len() + 4;
    let digits: String = text[start..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

/// The image resizer of the test thread. It gives a bitmap of the new size, and
/// does not resample the pixels.
struct SizeOnlyResizer;

impl ImageResizer for SizeOnlyResizer {
    fn resize_lanczos3(&self, _bitmap: &Bitmap, width: i32, height: i32) -> Option<Bitmap> {
        Bitmap::new(ImageInfo::n32_premul(width, height))
    }
}

/// `kSampleCompressPakContentsV5` of `data_pack_literal.cc`: uncompressed 4,
/// then Brotli 6, gzip 8 and zstd 9.
const SAMPLE_COMPRESS_PAK_V5: &[u8] = &[
    0x05, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x04, 0x00, 0x01, 0x00, 0x04, 0x00, 0x2e, 0x00,
    0x00, 0x00, 0x06, 0x00, 0x3a, 0x00, 0x00, 0x00, 0x08, 0x00, 0x52, 0x00, 0x00, 0x00, 0x09, 0x00,
    0x6f, 0x00, 0x00, 0x00, 0x00, 0x00, 0x84, 0x00, 0x00, 0x00, 0x0a, 0x00, 0x00, 0x00, 0x74, 0x68,
    0x69, 0x73, 0x20, 0x69, 0x73, 0x20, 0x69, 0x64, 0x20, 0x34, 0x1e, 0x9b, 0x0c, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x8f, 0x05, 0x80, 0x74, 0x68, 0x69, 0x73, 0x20, 0x69, 0x73, 0x20, 0x69, 0x64, 0x20,
    0x36, 0x03, 0x1f, 0x8b, 0x08, 0x00, 0x53, 0x99, 0x1f, 0x5d, 0x00, 0x03, 0x2b, 0xc9, 0xc8, 0x2c,
    0x56, 0x00, 0xa1, 0x14, 0x05, 0x0b, 0x00, 0x71, 0xa7, 0x0b, 0x4d, 0x0c, 0x00, 0x00, 0x00, 0x28,
    0xb5, 0x2f, 0xfd, 0x20, 0x0c, 0x61, 0x00, 0x00, 0x74, 0x68, 0x69, 0x73, 0x20, 0x69, 0x73, 0x20,
    0x69, 0x64, 0x20, 0x39,
];

/// `kSampleCompressScaledPakContents`: the 2x pack, with Brotli 6 "this is id
/// 6 x2".
const SAMPLE_COMPRESS_SCALED_PAK_V5: &[u8] = &[
    0x05, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x03, 0x00, 0x01, 0x00, 0x01, 0x00, 0x28, 0x00,
    0x00, 0x00, 0x04, 0x00, 0x28, 0x00, 0x00, 0x00, 0x06, 0x00, 0x34, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x4f, 0x00, 0x00, 0x00, 0x0a, 0x00, 0x01, 0x00, 0x74, 0x68, 0x69, 0x73, 0x20, 0x69, 0x73, 0x20,
    0x69, 0x64, 0x20, 0x34, 0x1e, 0x9b, 0x0f, 0x00, 0x00, 0x00, 0x00, 0x00, 0x0f, 0x07, 0x80, 0x74,
    0x68, 0x69, 0x73, 0x20, 0x69, 0x73, 0x20, 0x69, 0x64, 0x20, 0x36, 0x20, 0x78, 0x32, 0x03,
];

/// `kSamplePakContentsV4`: uncompressed 4 and 6, and 1 and 10 that are empty.
const SAMPLE_PAK_V4: &[u8] = &[
    0x04, 0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x01, 0x01, 0x00, 0x27, 0x00, 0x00, 0x00, 0x04,
    0x00, 0x27, 0x00, 0x00, 0x00, 0x06, 0x00, 0x33, 0x00, 0x00, 0x00, 0x0a, 0x00, 0x3f, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x3f, 0x00, 0x00, 0x00, 0x74, 0x68, 0x69, 0x73, 0x20, 0x69, 0x73, 0x20, 0x69,
    0x64, 0x20, 0x34, 0x74, 0x68, 0x69, 0x73, 0x20, 0x69, 0x73, 0x20, 0x69, 0x64, 0x20, 0x36,
];

/// `kSamplePakContents2x`: the 2x pack with 4 "this is id 4 2x".
const SAMPLE_PAK_2X: &[u8] = &[
    0x04, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x04, 0x00, 0x15, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x24, 0x00, 0x00, 0x00, 0x74, 0x68, 0x69, 0x73, 0x20, 0x69, 0x73, 0x20, 0x69, 0x64, 0x20,
    0x34, 0x20, 0x32, 0x78,
];

/// `kEmptyPakContents`: a version 4 pack with no resources.
const EMPTY_PAK: &[u8] = &[
    0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x0f, 0x00, 0x00, 0x00,
];

/// The pack of `GetRawDataResourceWhileAddingDataPack`: a version 4 pack with
/// no resources, and the end of the data as its last entry.
const EMPTY_PAK_DATA: &[u8] = &[
    0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x0f, 0x00, 0x00, 0x00,
];

/// The gzip member of "this is id 8" (in `kSampleCompressPakContentsV5`).
const GZIP_ID_8: &[u8] = &[
    0x1f, 0x8b, 0x08, 0x00, 0x53, 0x99, 0x1f, 0x5d, 0x00, 0x03, 0x2b, 0xc9, 0xc8, 0x2c, 0x56, 0x00,
    0xa1, 0x14, 0x05, 0x0b, 0x00, 0x71, 0xa7, 0x0b, 0x4d, 0x0c, 0x00, 0x00, 0x00,
];

/// The gzip member of the empty payload of `LoadDataResourceIntoCompressedEmpty`.
const GZIP_EMPTY: &[u8] = &[
    0x1f, 0x8b, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00,
];

/// The Brotli stream of "this is id 6" after its GRIT header.
const BROTLI_STREAM_ID_6: &[u8] = &[
    0x8f, 0x05, 0x80, 0x74, 0x68, 0x69, 0x73, 0x20, 0x69, 0x73, 0x20, 0x69, 0x64, 0x20, 0x36, 0x03,
];

/// The Brotli stream of "this is id 6 x2" after its GRIT header.
const BROTLI_STREAM_ID_6_X2: &[u8] = &[
    0x0f, 0x07, 0x80, 0x74, 0x68, 0x69, 0x73, 0x20, 0x69, 0x73, 0x20, 0x69, 0x64, 0x20, 0x36, 0x20,
    0x78, 0x32, 0x03,
];

/// The Brotli stream of the empty payload.
const BROTLI_STREAM_EMPTY: &[u8] = &[0x06];

/// The text that the streams of the fixtures decompress to. The streams are
/// Brotli and gzip, and the test codecs know these exact ones. Anything else
/// is a failure. The zstd frames are decoded from their raw blocks.
fn known_stream_plaintext(stream: &[u8]) -> Option<&'static [u8]> {
    if stream == GZIP_ID_8 {
        Some(b"this is id 8")
    } else if stream == GZIP_EMPTY {
        Some(b"")
    } else if stream == BROTLI_STREAM_ID_6 {
        Some(b"this is id 6")
    } else if stream == BROTLI_STREAM_ID_6_X2 {
        Some(b"this is id 6 x2")
    } else if stream == BROTLI_STREAM_EMPTY {
        Some(b"")
    } else {
        None
    }
}

/// Decodes a zstd frame that has a single segment, no checksum, no dictionary
/// and only raw blocks, as the fixtures have. Anything else gives `None`.
fn decode_zstd_raw_frame(data: &[u8]) -> Option<(u64, Vec<u8>)> {
    if !data.starts_with(&ZSTD_MAGIC) {
        return None;
    }
    let descriptor = *data.get(4)?;
    let single_segment = descriptor & 0x20 != 0;
    let has_checksum = descriptor & 0x04 != 0;
    let has_dictionary = descriptor & 0x03 != 0;
    if !single_segment || has_checksum || has_dictionary {
        return None;
    }
    let content_size_len = match descriptor >> 6 {
        0 => 1,
        1 => 2,
        2 => 4,
        _ => 8,
    };
    let content_size_bytes = data.get(5..5 + content_size_len)?;
    let mut content_size = 0u64;
    for (i, byte) in content_size_bytes.iter().enumerate() {
        content_size |= u64::from(*byte) << (8 * i);
    }
    if content_size_len == 2 {
        content_size += 256;
    }
    let mut at = 5 + content_size_len;
    let mut output = Vec::new();
    loop {
        let header = data.get(at..at + 3)?;
        let header =
            u32::from(header[0]) | (u32::from(header[1]) << 8) | (u32::from(header[2]) << 16);
        let last = header & 1 == 1;
        if (header >> 1) & 3 != 0 {
            return None;
        }
        let size = (header >> 3) as usize;
        output.extend_from_slice(data.get(at + 3..at + 3 + size)?);
        at += 3 + size;
        if last {
            break;
        }
    }
    Some((content_size, output))
}

/// Codecs for the fixtures. Gzip and Brotli recognise the exact streams of the
/// C++ fixtures; zstd decodes the raw blocks of the frames.
struct ContainerCodecs;

impl ResourceCodecs for ContainerCodecs {
    fn has_gzip_header(&self, data: &[u8]) -> bool {
        data.starts_with(&[0x1f, 0x8b])
    }

    fn gzip_uncompressed_size(&self, data: &[u8]) -> usize {
        let Some(tail) = data
            .len()
            .checked_sub(4)
            .and_then(|start| data.get(start..))
        else {
            return 0;
        };
        let bytes: [u8; 4] = tail.try_into().unwrap_or_default();
        u32::from_le_bytes(bytes) as usize
    }

    fn gzip_uncompress(&self, data: &[u8], expected_size: usize) -> Option<Vec<u8>> {
        let plain = known_stream_plaintext(data)?;
        (plain.len() == expected_size).then(|| plain.to_vec())
    }

    fn brotli_decompress(&self, data: &[u8], expected_size: usize) -> Option<Vec<u8>> {
        let plain = known_stream_plaintext(data)?;
        (plain.len() == expected_size).then(|| plain.to_vec())
    }

    fn zstd_frame_content_size(&self, data: &[u8]) -> Option<u64> {
        decode_zstd_raw_frame(data).map(|(size, _)| size)
    }

    fn zstd_decompress(&self, data: &[u8], expected_size: usize) -> Option<Vec<u8>> {
        let (_, output) = decode_zstd_raw_frame(data)?;
        (output.len() == expected_size).then_some(output)
    }

    /// Reads the size from the IHDR chunk of a [`fake_png`]. The pixels are
    /// not decoded.
    fn decode_png(&self, data: &[u8]) -> Option<Bitmap> {
        if !data.starts_with(&PNG_MAGIC) {
            return None;
        }
        let width = u32::from_be_bytes(data.get(16..20)?.try_into().ok()?);
        let height = u32::from_be_bytes(data.get(20..24)?.try_into().ok()?);
        Bitmap::new(ImageInfo::n32_premul(
            i32::try_from(width).ok()?,
            i32::try_from(height).ok()?,
        ))
    }

    fn decode_jpeg(&self, _data: &[u8]) -> Option<Bitmap> {
        None
    }

    /// Gives a bitmap of the new size. The pixels are not resampled.
    fn resize_lanczos3(&self, _bitmap: &Bitmap, width: i32, height: i32) -> Option<Bitmap> {
        Bitmap::new(ImageInfo::n32_premul(width, height))
    }

    fn is_valid_url(&self, _string: &[u16]) -> bool {
        false
    }

    /// Makes an unscaled image of the `"w"` and `"h"` of the animation.
    fn parse_lottie_as_still_image(&self, data: Vec<u8>) -> ImageSkia {
        let width = json_number(&data, "w").unwrap_or(0);
        let height = json_number(&data, "h").unwrap_or(0);
        Bitmap::new(ImageInfo::n32_premul(width, height))
            .and_then(ImageSkia::create_from_1x_bitmap)
            .unwrap_or_else(|| ImageSkia::from_rep(ImageSkiaRep::default()))
    }

    fn parse_lottie_as_themed_still_image(&self, _data: Vec<u8>) -> ImageModel {
        ImageModel::from_image_skia(ImageSkia::from_rep(ImageSkiaRep::default()))
    }
}

/// A delegate that counts the calls that reach it and gives no resources.
#[derive(Default)]
struct CountingDelegate {
    load_bytes_calls: Rc<Cell<u32>>,
    raw_calls: Rc<Cell<u32>>,
}

impl Delegate for CountingDelegate {
    fn get_path_for_resource_pack(
        &self,
        pack_path: &Path,
        _scale_factor: ResourceScaleFactor,
    ) -> PathBuf {
        pack_path.to_path_buf()
    }

    fn get_image_named(&self, _resource_id: i32) -> Option<Image> {
        None
    }

    fn get_native_image_named(&self, _resource_id: i32) -> Option<Image> {
        None
    }

    fn has_data_resource(&self, _resource_id: i32) -> bool {
        false
    }

    fn load_data_resource_bytes(
        &self,
        _resource_id: i32,
        _scale_factor: ResourceScaleFactor,
    ) -> Option<Vec<u8>> {
        self.load_bytes_calls.set(self.load_bytes_calls.get() + 1);
        None
    }

    fn load_data_resource_string(&self, _resource_id: i32) -> Option<Vec<u8>> {
        None
    }

    fn get_raw_data_resource(
        &self,
        _resource_id: i32,
        _scale_factor: ResourceScaleFactor,
    ) -> Option<&[u8]> {
        self.raw_calls.set(self.raw_calls.get() + 1);
        None
    }

    fn get_localized_string(&self, _message_id: i32) -> Option<String16> {
        None
    }
}

/// A bundle with the generated loader and codecs, and the files it can load.
fn bundle_with_files(
    delegate: Option<Box<dyn Delegate>>,
) -> (ResourceBundle<FakeFontListFactory>, FakeFiles) {
    let files = FakeFiles::default();
    let services = ResourceBundleServices {
        factory: FakeFontListFactory,
        loader: Box::new(GeneratedLoader {
            files: files.clone(),
        }),
        codecs: Rc::new(ContainerCodecs),
        paths: Paths::default(),
        options: BundleOptions {
            mangle_localized_strings: false,
            is_chromeos: false,
            enable_hidpi: false,
            ui_font_family_cros_string_id: None,
        },
    };
    (ResourceBundle::new(services, delegate), files)
}

/// A bundle whose locale pack is `locale_pak`, as `CreateResourceBundleWithLocalePak`.
fn bundle_with_locale_pak(locale_pak: &[u8]) -> ResourceBundle<FakeFontListFactory> {
    let (mut bundle, _files) = bundle_with_files(None);
    let pack = parse_pack(locale_pak, ResourceScaleFactor::ScaleFactorNone);
    let Ok(pack) = pack else {
        panic!("the test locale pack is malformed");
    };
    bundle.locale_resources_data.push(Box::new(pack));
    bundle
}

/// A bundle whose locale pack is empty, as `CreateResourceBundleWithEmptyLocalePak`
/// makes. The image tests of the C++ file use it.
fn image_test_bundle() -> (ResourceBundle<FakeFontListFactory>, FakeFiles) {
    let (mut bundle, files) = bundle_with_files(None);
    let pack = parse_pack(EMPTY_PAK, ResourceScaleFactor::ScaleFactorNone);
    let Ok(pack) = pack else {
        panic!("the empty locale pack is malformed");
    };
    bundle.locale_resources_data.push(Box::new(pack));
    (bundle, files)
}

/// The contents of `kSampleCompressPakContentsV5`.
fn sample_compress_pak_v5() -> Vec<u8> {
    SAMPLE_COMPRESS_PAK_V5.to_vec()
}

/// `ResourceBundleTest::DelegateLoadDataResourceInto`.
#[test]
fn delegate_load_data_resource_into() {
    let delegate = CountingDelegate::default();
    let load_bytes_calls = Rc::clone(&delegate.load_bytes_calls);
    let raw_calls = Rc::clone(&delegate.raw_calls);
    let (mut bundle, _files) = bundle_with_files(Some(Box::new(delegate)));
    bundle.add_data_pack_from_buffer(
        &sample_compress_pak_v5(),
        ResourceScaleFactor::ScaleFactorNone,
    );

    // With a delegate, the bundle does not read the packs, and the allocator
    // is never called.
    let allocated = bundle.load_data_resource_into(4, |_size: usize| -> &mut [u8] {
        panic!("the allocator must not be called");
    });
    assert!(!allocated);
    assert_eq!(load_bytes_calls.get(), 0);
    assert_eq!(raw_calls.get(), 0);
}

/// `ResourceBundleTest::IsCompressed`.
#[test]
fn is_compressed() {
    let (mut bundle, files) = bundle_with_files(None);
    files.write("/test/sample.pak", sample_compress_pak_v5());
    bundle.add_data_pack_from_path(
        Path::new("/test/sample.pak"),
        ResourceScaleFactor::K100Percent,
    );

    assert!(!bundle.is_compressed(1));
    assert!(!bundle.is_compressed(4));
    assert!(bundle.is_compressed(6));
    assert!(bundle.is_compressed(8));
    assert!(bundle.is_compressed(9));
    // A resource ID that is not in the pack.
    assert!(!bundle.is_compressed(200));
}

/// `ResourceBundleTest::LocaleDataPakExists`. The locale file is written to a
/// directory of the test, as the build puts it in the locales directory.
#[test]
fn locale_data_pak_exists_test() {
    let dir = std::env::temp_dir().join(format!(
        "ui-base-s2-locale-data-pak-exists-{}",
        std::process::id()
    ));
    assert!(std::fs::create_dir_all(&dir).is_ok());
    assert!(std::fs::write(dir.join("en-US.pak"), b"").is_ok());
    let paths = Paths {
        assets_dir: None,
        locales_dir: Some(dir.clone()),
    };

    assert!(locale_data_pak_exists(
        &paths,
        &TestTag("en-US"),
        Gender::default()
    ));
    assert!(!locale_data_pak_exists(
        &paths,
        &TestTag("en-JP"),
        Gender::default()
    ));

    assert!(std::fs::remove_dir_all(&dir).is_ok());
}

/// A language tag for [`locale_data_pak_exists`].
#[derive(Clone, PartialEq)]
struct TestTag(&'static str);

impl LanguageTag for TestTag {
    fn tag_string(&self) -> &str {
        self.0
    }

    fn language_subtag(&self) -> &str {
        self.0.split('-').next().unwrap_or_default()
    }
}

/// `ResourceBundleImageTest::HasDataResource`.
#[test]
fn has_data_resource() {
    let (mut bundle, files) = image_test_bundle();
    files.write("/test/sample.pak", sample_compress_pak_v5());
    bundle.add_data_pack_from_path(
        Path::new("/test/sample.pak"),
        ResourceScaleFactor::ScaleFactorNone,
    );

    assert!(!bundle.has_data_resource(1));
    assert!(bundle.has_data_resource(4));
    assert!(bundle.has_data_resource(6));
    assert!(bundle.has_data_resource(8));
    assert!(!bundle.has_data_resource(200));
}

/// `ResourceBundleImageTest::LoadDataResourceBytes`.
#[test]
fn load_data_resource_bytes() {
    let (mut bundle, files) = image_test_bundle();
    files.write("/test/sample.pak", sample_compress_pak_v5());
    bundle.add_data_pack_from_path(
        Path::new("/test/sample.pak"),
        ResourceScaleFactor::ScaleFactorNone,
    );

    // Uncompressed data.
    assert_eq!(
        bundle.load_data_resource_bytes(4).as_deref(),
        Some(&b"this is id 4"[..])
    );
    // Brotli, gzip and zstd data is decompressed.
    assert_eq!(
        bundle.load_data_resource_bytes(6).as_deref(),
        Some(&b"this is id 6"[..])
    );
    assert_eq!(
        bundle.load_data_resource_bytes(8).as_deref(),
        Some(&b"this is id 8"[..])
    );
}

/// `ResourceBundleImageTest::LoadDataResourceBytesNotFound`: a missing resource
/// and a missing file are both a `None`, not a crash.
#[test]
fn load_data_resource_bytes_not_found() {
    let (mut bundle, files) = image_test_bundle();
    files.write("/test/sample.pak", EMPTY_PAK.to_vec());
    bundle.add_data_pack_from_path(
        Path::new("/test/sample.pak"),
        ResourceScaleFactor::K100Percent,
    );

    let unfound_resource_id = 10000;
    assert_eq!(bundle.load_data_resource_bytes(unfound_resource_id), None);

    // A pack file that does not exist fails to load, and the bundle goes on.
    bundle.add_data_pack_from_path(
        Path::new("/test/non-existant-file.pak"),
        ResourceScaleFactor::ScaleFactorNone,
    );
    assert_eq!(bundle.load_data_resource_bytes(unfound_resource_id), None);
}

/// `ResourceBundleImageTest::LoadDataResourceStringForScale`.
#[test]
fn load_data_resource_string_for_scale() {
    let (mut bundle, files) = image_test_bundle();
    files.write("/test/sample.pak", sample_compress_pak_v5());
    files.write(
        "/test/sample_2x.pak",
        SAMPLE_COMPRESS_SCALED_PAK_V5.to_vec(),
    );
    bundle.add_data_pack_from_path(
        Path::new("/test/sample.pak"),
        ResourceScaleFactor::K100Percent,
    );
    bundle.add_data_pack_from_path(
        Path::new("/test/sample_2x.pak"),
        ResourceScaleFactor::K200Percent,
    );

    // Resource 6 is in both packs, so the scale decides which one is used.
    assert_eq!(
        bundle.load_data_resource_string_for_scale(6, ResourceScaleFactor::K100Percent),
        b"this is id 6"
    );
    assert_eq!(
        bundle.load_data_resource_string_for_scale(6, ResourceScaleFactor::K200Percent),
        b"this is id 6 x2"
    );
}

/// `ResourceBundleImageTest::LoadLocalizedResourceString`.
#[test]
fn load_localized_resource_string() {
    let (mut bundle, files) = image_test_bundle();
    files.write("/test/sample.pak", sample_compress_pak_v5());
    bundle.add_data_pack_from_path(
        Path::new("/test/sample.pak"),
        ResourceScaleFactor::ScaleFactorNone,
    );

    assert_eq!(bundle.load_localized_resource_string(6), b"this is id 6");
    assert_eq!(bundle.load_localized_resource_string(8), b"this is id 8");
    assert_eq!(bundle.load_localized_resource_string(9), b"this is id 9");
}

/// `ResourceBundleImageTest::GetLocalizedStringEmptyEntryDoesNotDump`. An empty
/// entry in the locale pack is not a missing one, so no dump is counted.
#[test]
fn get_localized_string_empty_entry_does_not_dump() {
    let locale_pak = write_pack(1, &[(1, b""), (2, b"non-empty")]);
    let mut bundle = bundle_with_locale_pak(&locale_pak);

    assert_eq!(bundle.get_localized_string(1), utf16(""));
    assert_eq!(bundle.get_localized_string(2), utf16("non-empty"));
    assert_eq!(bundle.dump_without_crashing_calls(), 0);
}

/// The branch that the C++ reports: no locale resources are loaded, so the
/// string is empty and one dump is counted. Without this, the count of 0 above
/// could not tell a working counter from a dead one.
#[test]
fn get_localized_string_without_locale_resources_counts_a_dump() {
    let (mut bundle, _files) = bundle_with_files(None);

    assert_eq!(bundle.get_localized_string(1), utf16(""));
    assert_eq!(bundle.dump_without_crashing_calls(), 1);
}

/// `ResourceBundleImageTest::LoadDataResourceString`.
#[test]
fn load_data_resource_string() {
    let (mut bundle, files) = image_test_bundle();
    files.write("/test/sample.pak", sample_compress_pak_v5());
    bundle.add_data_pack_from_path(
        Path::new("/test/sample.pak"),
        ResourceScaleFactor::ScaleFactorNone,
    );

    // Resources 6, 8 and 9 are compressed, and come back uncompressed.
    assert_eq!(bundle.load_data_resource_string(6), b"this is id 6");
    assert_eq!(bundle.load_data_resource_string(8), b"this is id 8");
    assert_eq!(bundle.load_data_resource_string(9), b"this is id 9");
    assert_eq!(
        bundle.load_data_resource_bytes(9).as_deref(),
        Some(&b"this is id 9"[..])
    );
    // Resource 4 is not compressed, and comes back as it is.
    assert_eq!(bundle.load_data_resource_string(4), b"this is id 4");
}

/// `ResourceBundleImageTest::LoadDataResourceInto`.
#[test]
fn load_data_resource_into() {
    let (mut bundle, files) = image_test_bundle();
    files.write("/test/sample.pak", sample_compress_pak_v5());
    bundle.add_data_pack_from_path(
        Path::new("/test/sample.pak"),
        ResourceScaleFactor::ScaleFactorNone,
    );

    // Uncompressed, Brotli, gzip and zstd.
    let cases: [(i32, &[u8]); 4] = [
        (4, b"this is id 4"),
        (6, b"this is id 6"),
        (8, b"this is id 8"),
        (9, b"this is id 9"),
    ];
    for (resource_id, expected) in cases {
        let mut buffer = Vec::new();
        let mut allocate_calls = 0;
        assert!(
            bundle.load_data_resource_into(resource_id, |size: usize| {
                allocate_calls += 1;
                buffer.resize(size, 0);
                buffer.as_mut_slice()
            }),
            "resource {resource_id}"
        );
        assert_eq!(allocate_calls, 1, "resource {resource_id}");
        assert_eq!(buffer, expected, "resource {resource_id}");

        // An allocator that returns an empty span aborts without writing.
        let mut abort_calls = 0;
        let mut abort_size = 0;
        assert!(
            !bundle.load_data_resource_into(resource_id, |size: usize| -> &mut [u8] {
                abort_calls += 1;
                abort_size = size;
                &mut []
            }),
            "resource {resource_id}"
        );
        assert_eq!(abort_calls, 1, "resource {resource_id}");
        assert_eq!(abort_size, expected.len(), "resource {resource_id}");
    }

    // A resource that does not exist.
    assert!(
        !bundle.load_data_resource_into(200, |_size: usize| -> &mut [u8] {
            panic!("the allocator must not be called for a missing resource");
        })
    );
}

/// `ResourceBundleImageTest::LoadDataResourceIntoCompressedEmpty`. The empty
/// compressed payloads have headers that are not empty.
#[test]
fn load_data_resource_into_compressed_empty() {
    let gzip_empty: &[u8] =
        b"\x1f\x8b\x08\x00\x00\x00\x00\x00\x00\x03\x03\x00\x00\x00\x00\x00\x00\x00\x00\x00";
    let brotli_empty: &[u8] = b"\x1e\x9b\x00\x00\x00\x00\x00\x00\x06";
    let zstd_empty: &[u8] = b"\x28\xb5\x2f\xfd\x20\x00\x01\x00\x00";
    let locale_pak = write_pack(0, &[(1, gzip_empty), (2, brotli_empty), (3, zstd_empty)]);

    let (mut bundle, files) = image_test_bundle();
    files.write("/test/compressed_empty.pak", locale_pak);
    bundle.add_data_pack_from_path(
        Path::new("/test/compressed_empty.pak"),
        ResourceScaleFactor::ScaleFactorNone,
    );

    for resource_id in [1, 2, 3] {
        assert_eq!(
            bundle.load_data_resource_string(resource_id),
            b"",
            "resource {resource_id}"
        );
        assert!(
            !bundle.load_data_resource_into(resource_id, |_size: usize| -> &mut [u8] {
                panic!("the allocator must not be called for an empty resource");
            }),
            "resource {resource_id}"
        );
    }
}

/// `ResourceBundleImageTest::GetRawDataResource`.
#[test]
fn get_raw_data_resource() {
    let (mut bundle, files) = image_test_bundle();
    files.write("/test/sample.pak", SAMPLE_PAK_V4.to_vec());
    files.write("/test/sample_2x.pak", SAMPLE_PAK_2X.to_vec());
    bundle.add_data_pack_from_path(
        Path::new("/test/sample.pak"),
        ResourceScaleFactor::K100Percent,
    );
    bundle.add_data_pack_from_path(
        Path::new("/test/sample_2x.pak"),
        ResourceScaleFactor::K200Percent,
    );

    // Resource 4 is in both packs, so the scale decides which one is used.
    assert_eq!(
        bundle.get_raw_data_resource_for_scale(4, ResourceScaleFactor::K100Percent),
        b"this is id 4"
    );
    assert_eq!(
        bundle.get_raw_data_resource_for_scale(4, ResourceScaleFactor::K200Percent),
        b"this is id 4 2x"
    );
    // Resource 6 is only in the 1x pack, so both scales give it.
    assert_eq!(
        bundle.get_raw_data_resource_for_scale(6, ResourceScaleFactor::K100Percent),
        b"this is id 6"
    );
    assert_eq!(
        bundle.get_raw_data_resource_for_scale(6, ResourceScaleFactor::K200Percent),
        b"this is id 6"
    );
}

/// `ResourceBundleImageTest::GetRawDataResourceWhileAddingDataPack`. The C++
/// test reads from a second thread while the packs are added. The bundle is
/// used on one thread here, so the reads run before and after the adds.
#[test]
fn get_raw_data_resource_while_adding_data_pack() {
    let missing_resource_id = 42;
    let (mut bundle, files) = image_test_bundle();
    files.write("/test/empty.pak", EMPTY_PAK_DATA.to_vec());
    bundle.add_data_pack_from_path(
        Path::new("/test/empty.pak"),
        ResourceScaleFactor::ScaleFactorNone,
    );

    let check_missing = |bundle: &ResourceBundle<FakeFontListFactory>| {
        assert!(!bundle.has_data_resource(missing_resource_id));
        assert!(bundle.get_raw_data_resource(missing_resource_id).is_empty());
    };
    check_missing(&bundle);
    for _ in 0..256 {
        bundle.add_data_pack_from_path(
            Path::new("/test/empty.pak"),
            ResourceScaleFactor::ScaleFactorNone,
        );
        check_missing(&bundle);
    }
    assert!(!bundle.has_data_resource(missing_resource_id));
}

/// `utf16` of a literal, as the strings that the bundle returns.
fn utf16(text: &str) -> String16 {
    text.encode_utf16().collect()
}

/// `ResourceBundleImageTest::GetImageNamed`: the image has a representation
/// for each supported scale, and the others are scaled from them.
#[test]
fn get_image_named() {
    assert!(set_supported_resource_scale_factors(&[
        ResourceScaleFactor::K100Percent,
        ResourceScaleFactor::K200Percent,
    ]));
    // Scaling an image to 1.4x resamples it, as the C++ does with Skia.
    set_image_resizer(Some(Rc::new(SizeOnlyResizer)));
    let (mut bundle, files) = image_test_bundle();
    files.write(
        "/test/sample_1x.pak",
        write_pack(0, &[(3, &fake_png(10, &[]))]),
    );
    files.write(
        "/test/sample_2x.pak",
        write_pack(0, &[(3, &fake_png(20, &[]))]),
    );
    bundle.add_data_pack_from_path(
        Path::new("/test/sample_1x.pak"),
        ResourceScaleFactor::K100Percent,
    );
    bundle.add_data_pack_from_path(
        Path::new("/test/sample_2x.pak"),
        ResourceScaleFactor::K200Percent,
    );
    assert_eq!(
        bundle.get_max_resource_scale_factor(),
        ResourceScaleFactor::K200Percent
    );

    let Some(image_skia) = bundle.get_image_skia_named(3) else {
        panic!("resource 3 is in the packs");
    };
    // Linux loads the 1x image first.
    let first = image_skia.image_reps();
    assert_eq!(
        get_supported_resource_scale_factor(first[0].scale()),
        Some(ResourceScaleFactor::K100Percent)
    );

    let rep = image_skia.get_representation(1.0);
    assert_eq!(
        get_supported_resource_scale_factor(rep.scale()),
        Some(ResourceScaleFactor::K100Percent)
    );
    let rep = image_skia.get_representation(2.0);
    assert_eq!(
        get_supported_resource_scale_factor(rep.scale()),
        Some(ResourceScaleFactor::K200Percent)
    );

    // A 1.4x request gets either the 1x or the 2x image.
    let rep = image_skia.get_representation(1.4);
    let factor = get_supported_resource_scale_factor(rep.scale());
    assert!(
        factor == Some(ResourceScaleFactor::K100Percent)
            || factor == Some(ResourceScaleFactor::K200Percent)
    );
    // The image is scaled to a scale that is not supported.
    assert_eq!(image_skia.get_representation(1.4).scale(), 1.4);
}

/// `ResourceBundleImageTest::GetImageNamedFallback1x`: a 2x image that GRIT
/// marked as a 1x fallback is resized to the 2x size.
#[test]
fn get_image_named_fallback1x() {
    assert!(set_supported_resource_scale_factors(&[
        ResourceScaleFactor::K100Percent,
        ResourceScaleFactor::K200Percent,
    ]));
    // The 1x image is resized to the 2x size, as the C++ does with Skia.
    set_image_resizer(Some(Rc::new(SizeOnlyResizer)));
    let (mut bundle, files) = image_test_bundle();
    files.write(
        "/test/sample.pak",
        write_pack(0, &[(3, &fake_png(10, &[]))]),
    );
    files.write(
        "/test/sample_2x.pak",
        write_pack(0, &[(3, &fake_png(10, &PNG_SCALE_CHUNK))]),
    );
    bundle.add_data_pack_from_path(
        Path::new("/test/sample.pak"),
        ResourceScaleFactor::K100Percent,
    );
    bundle.add_data_pack_from_path(
        Path::new("/test/sample_2x.pak"),
        ResourceScaleFactor::K200Percent,
    );

    let Some(image_skia) = bundle.get_image_skia_named(3) else {
        panic!("resource 3 is in the packs");
    };
    let rep = image_skia.get_representation(2.0);
    assert_eq!(
        get_supported_resource_scale_factor(rep.scale()),
        Some(ResourceScaleFactor::K200Percent)
    );
    assert_eq!(rep.pixel_width(), 20);
    assert_eq!(rep.pixel_height(), 20);
}

/// `ResourceBundleImageTest::FallbackToNone`: with only the scale-independent
/// pack, the image has one representation, which is unscaled.
#[test]
fn fallback_to_none() {
    assert!(set_supported_resource_scale_factors(&[
        ResourceScaleFactor::K100Percent,
        ResourceScaleFactor::K200Percent,
        ResourceScaleFactor::K300Percent,
    ]));
    let (mut bundle, files) = image_test_bundle();
    files.write(
        "/test/sample.pak",
        write_pack(0, &[(3, &fake_png(10, &[]))]),
    );
    bundle.add_data_pack_from_path(
        Path::new("/test/sample.pak"),
        ResourceScaleFactor::ScaleFactorNone,
    );

    let Some(image_skia) = bundle.get_image_skia_named(3) else {
        panic!("resource 3 is in the pack");
    };
    let reps = image_skia.image_reps();
    assert_eq!(reps.len(), 1);
    assert!(reps[0].unscaled());
    assert_eq!(
        get_supported_resource_scale_factor(reps[0].scale()),
        Some(ResourceScaleFactor::K100Percent)
    );
}

/// `kLottieData`: the width and height attributes are 200, and the text has the
/// "LOTTIE" prefix that GRIT adds.
const LOTTIE_DATA: &str = r##"LOTTIE{
    "v": "5.5.2",
    "fr": 1,
    "ip": 0,
    "op": 1,
    "w": 200,
    "h": 200,
    "ddd": 0,
    "assets": [],
    "layers": [
        {
        "ty": 1,
        "ip": 0,
        "op": 1,
        "st": 0,
        "ks": {},
        "sc": "#ff0000",
        "sh": 200,
        "sw": 200
        }
    ]
    }"##;

/// `kLottieExpected`: the data after the prefix is removed.
const LOTTIE_EXPECTED: &str = r##"{
    "v": "5.5.2",
    "fr": 1,
    "ip": 0,
    "op": 1,
    "w": 200,
    "h": 200,
    "ddd": 0,
    "assets": [],
    "layers": [
        {
        "ty": 1,
        "ip": 0,
        "op": 1,
        "st": 0,
        "ks": {},
        "sc": "#ff0000",
        "sh": 200,
        "sw": 200
        }
    ]
    }"##;

/// `ResourceBundleImageTest::Lottie`: the prefix is removed from the data, and
/// the image is an unscaled image of the animation's size.
#[test]
fn lottie() {
    assert!(set_supported_resource_scale_factors(&[
        ResourceScaleFactor::K100Percent,
        ResourceScaleFactor::K200Percent,
    ]));
    let lottie = LOTTIE_DATA.as_bytes();
    let expected = LOTTIE_EXPECTED.as_bytes();
    let (mut bundle, files) = image_test_bundle();
    files.write("/test/sample.pak", write_pack(0, &[(3, lottie)]));
    bundle.add_data_pack_from_path(
        Path::new("/test/sample.pak"),
        ResourceScaleFactor::ScaleFactorNone,
    );

    assert_eq!(bundle.get_lottie_data_for(3).as_deref(), Some(expected));

    let Some(image_skia) = bundle.get_image_skia_named(3) else {
        panic!("resource 3 is in the pack");
    };
    // An unscaled image always has scale 1.
    assert_eq!(image_skia.get_representation(2.0).scale(), 1.0);
    assert_eq!(image_skia.get_representation(1.0).scale(), 1.0);
    assert_eq!(image_skia.get_representation(1.4).scale(), 1.0);
    assert_eq!(image_skia.width(), 200);
    assert_eq!(image_skia.height(), 200);
    assert!(image_skia.image_reps()[0].unscaled());
}
