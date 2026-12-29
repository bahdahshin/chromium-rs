// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/file_util/single_file_tar_reader.{h,cc}`.

/// https://www.gnu.org/software/tar/manual/html_node/Standard.html
const HEADER_SIZE: usize = 512;
const FILE_SIZE_FIELD_OFFSET: usize = 124;
const FILE_SIZE_FIELD_LENGTH: usize = 12;

/// A reader of tar archives with limited function. It only supports a tar
/// archive with a single file entry.
#[derive(Debug, Default)]
pub struct SingleFileTarReader {
    /// Populated once the size has been parsed. The value 0 means the file in
    /// the tar is empty.
    tar_content_size: Option<u64>,
    bytes_processed: u64,
}

impl SingleFileTarReader {
    /// Creates a reader that has read nothing yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Extracts a chunk of the tar file. To fully extract the file, the caller
    /// has to repeatedly call this function until `is_complete()` returns true.
    ///
    /// Returns false if `src_buffer` is an invalid tar chunk. If not,
    /// `dst_buffer` is set to a slice within `src_buffer`.
    pub fn extract_chunk<'a>(&mut self, src_buffer: &'a [u8], dst_buffer: &mut &'a [u8]) -> bool {
        *dst_buffer = src_buffer;
        let content_size = match self.tar_content_size {
            Some(size) => size,
            None => {
                // We haven't read the header.
                if src_buffer.len() < HEADER_SIZE {
                    return false;
                }
                // The file header checksum is not checked.
                let Some(field) = src_buffer
                    .get(FILE_SIZE_FIELD_OFFSET..FILE_SIZE_FIELD_OFFSET + FILE_SIZE_FIELD_LENGTH)
                else {
                    return false;
                };
                let Some(size) = read_octal_number(field) else {
                    return false;
                };
                self.tar_content_size = Some(size);
                // Drop the header.
                *dst_buffer = src_buffer.get(HEADER_SIZE..).unwrap_or_default();
                size
            }
        };

        if self.bytes_processed > content_size {
            return false;
        }
        let bytes_remaining = content_size - self.bytes_processed;

        // A tar file always has a padding at the end of the file. If
        // `dst_buffer` contains the padding, drop it.
        let current = *dst_buffer;
        if current.len() as u64 > bytes_remaining {
            // `bytes_remaining` is smaller than `current.len()`, so it fits in
            // a usize.
            let keep = usize::try_from(bytes_remaining).unwrap_or(current.len());
            *dst_buffer = current.get(..keep).unwrap_or(current);
        }

        self.bytes_processed += dst_buffer.len() as u64;
        true
    }

    /// Returns true once the whole file has been extracted.
    pub fn is_complete(&self) -> bool {
        match self.tar_content_size {
            None => false,
            Some(size) => size <= self.bytes_processed,
        }
    }

    /// The size of the file in the tar, once the header has been read.
    /// The return type is u64, because this reader supports large files such
    /// as OS image files.
    pub fn tar_content_size(&self) -> Option<u64> {
        self.tar_content_size
    }

    /// The number of file bytes that have been extracted so far.
    pub fn bytes_processed(&self) -> u64 {
        self.bytes_processed
    }
}

/// Reads a number in a tar file header. It is normally a null-terminated octal
/// ASCII number but can be a big-endian integer with padding when the GNU
/// extension is used. The size of `buffer` must be at least 8.
fn read_octal_number(buffer: &[u8]) -> Option<u64> {
    let length = buffer.len();
    if length < 8 {
        return None;
    }

    let mut num: u64 = 0;

    // In the GNU tar extension, when the number starts with an invalid ASCII
    // character 0x80, the last 8 bytes of the field are read as a big-endian
    // integer.
    // https://www.gnu.org/software/tar/manual/html_node/Extensions.html
    if buffer.first() == Some(&0x80) {
        let tail = buffer.get(length - 8..).unwrap_or_default();
        for &byte in tail {
            num = (num << 8).wrapping_add(u64::from(byte));
        }
        return Some(num);
    }

    for &byte in buffer {
        // POSIX requires numeric fields to be terminated with either a space
        // or a NUL. Stop reading when either is encountered.
        if byte == 0 || byte == b' ' {
            break;
        }
        // Only octal digits are valid. Other bytes, including non-ASCII ones,
        // make the number invalid.
        if !(b'0'..=b'7').contains(&byte) {
            return None;
        }
        num = num.wrapping_mul(8).wrapping_add(u64::from(byte - b'0'));
    }
    Some(num)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TAR_BUFFER_SIZE: usize = 8192;

    /// Builds a tar archive with one file of `content`, in the layout of a
    /// GNU tar archive. The C++ tests read test.tar from the test data, which
    /// is not in the source tree, so the same layout is built here.
    fn make_tar(content: &[u8]) -> Vec<u8> {
        let mut header = [0u8; HEADER_SIZE];
        let size_field = format!("{:011o}\0", content.len());
        header[FILE_SIZE_FIELD_OFFSET..FILE_SIZE_FIELD_OFFSET + FILE_SIZE_FIELD_LENGTH]
            .copy_from_slice(size_field.as_bytes());
        let mut archive = header.to_vec();
        archive.extend_from_slice(content);
        // Padding to a whole block.
        let padding = (HEADER_SIZE - content.len() % HEADER_SIZE) % HEADER_SIZE;
        archive.resize(archive.len() + padding, 0);
        // Two zero blocks mark the end of the archive.
        archive.resize(archive.len() + 2 * HEADER_SIZE, 0);
        archive
    }

    /// Feeds `archive` to a reader in pieces of `chunk_size` bytes, until the
    /// reader reports completion, and collects the extracted bytes.
    fn extract_all(archive: &[u8], chunk_size: usize) -> (SingleFileTarReader, Vec<u8>) {
        let mut reader = SingleFileTarReader::new();
        let mut contents = Vec::new();
        for piece in archive.chunks(chunk_size) {
            if reader.is_complete() {
                break;
            }
            let mut dst: &[u8] = &[];
            assert!(reader.extract_chunk(piece, &mut dst));
            contents.extend_from_slice(dst);
        }
        assert!(reader.is_complete());
        (reader, contents)
    }

    #[test]
    fn extract_tar_file() {
        // Generated by echo foo | xxd --include
        let archive = make_tar(&[0x66, 0x6f, 0x6f, 0x0a]);
        let (reader, contents) = extract_all(&archive, TAR_BUFFER_SIZE);
        assert_eq!(Some(4), reader.tar_content_size());
        assert_eq!(4, reader.bytes_processed());
        assert_eq!(vec![0x66, 0x6f, 0x6f, 0x0a], contents);
    }

    #[test]
    fn extract_tar_file_in_small_chunks() {
        // The header is one 512-byte call, then the data comes in a call of its
        // own, after the header block.
        let archive = make_tar(&[0x66, 0x6f, 0x6f, 0x0a]);
        let (reader, contents) = extract_all(&archive, HEADER_SIZE);
        assert_eq!(Some(4), reader.tar_content_size());
        assert_eq!(4, reader.bytes_processed());
        assert_eq!(vec![0x66, 0x6f, 0x6f, 0x0a], contents);
    }

    #[test]
    fn read_octal_number() {
        // Test the common case of null-terminated octal ASCII number.
        // Generated by echo -en '00000000123\x00' | xxd --include
        let number = [
            0x30, 0x30, 0x30, 0x30, 0x30, 0x30, 0x30, 0x30, 0x31, 0x32, 0x33, 0x00,
        ];
        assert_eq!(Some(83), super::read_octal_number(&number));

        // Test space termination.
        let space_terminated = [
            0x30, 0x30, 0x30, 0x30, 0x30, 0x30, 0x30, 0x30, 0x31, 0x32, 0x33, 0x20,
        ];
        assert_eq!(Some(83), super::read_octal_number(&space_terminated));

        // Test the case of big-endian integer with padding.
        // 20bc13a00(16) = 8787147264(10)
        let big_number = [
            0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x0b, 0xc1, 0x3a, 0x00,
        ];
        assert_eq!(Some(8787147264), super::read_octal_number(&big_number));

        // Test that read_octal_number returns None when the input is shorter
        // than 8 bytes.
        let short_number = [0x30, 0x30, 0x30, 0x30, 0x30, 0x30];
        assert_eq!(None, super::read_octal_number(&short_number));

        // Test an invalid character returning None. Non-ASCII bytes such as
        // 0xFF must not be read as negative values.
        let invalid_number = [
            0xFF, 0x30, 0x30, 0x30, 0x30, 0x30, 0x30, 0x30, 0x31, 0x32, 0x33, 0x00,
        ];
        assert_eq!(None, super::read_octal_number(&invalid_number));
    }

    #[test]
    fn empty_file() {
        // An archive with an empty file. The C++ test reads empty_file.tar,
        // which is not in the source tree, so an archive with the same layout
        // is built here.
        let archive = make_tar(&[]);
        let mut reader = SingleFileTarReader::new();
        let mut dst: &[u8] = &[];
        assert!(reader.extract_chunk(&archive[..TAR_BUFFER_SIZE.min(archive.len())], &mut dst));
        assert!(reader.is_complete());
        assert_eq!(Some(0), reader.tar_content_size());
        assert_eq!(0, reader.bytes_processed());
    }

    #[test]
    fn rejects_short_header_and_bad_size_field() {
        let mut reader = SingleFileTarReader::new();
        let mut dst: &[u8] = &[];
        // Less than one header block.
        assert!(!reader.extract_chunk(&[0u8; 100], &mut dst));
        assert_eq!(None, reader.tar_content_size());
        assert!(!reader.is_complete());

        // A size field with a non-octal digit.
        let mut archive = make_tar(&[1, 2, 3]);
        archive[FILE_SIZE_FIELD_OFFSET] = b'9';
        let mut reader = SingleFileTarReader::new();
        assert!(!reader.extract_chunk(&archive, &mut dst));
        assert_eq!(None, reader.tar_content_size());
    }
}
