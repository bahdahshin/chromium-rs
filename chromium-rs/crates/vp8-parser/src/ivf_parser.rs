// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Parser for the IVF container, which libvpx uses for VP8 and VP9 streams.
//!
//! Ported from `media/parsers/ivf_parser.{h,cc}`. See the crate documentation
//! for differences.

use crate::{Cursor, Error};

/// Size of the IVF file header in bytes.
pub const IVF_FILE_HEADER_SIZE: usize = 32;
/// Size of the per-frame header in bytes.
pub const IVF_FRAME_HEADER_SIZE: usize = 12;
/// Signature at the start of every IVF file.
pub const IVF_HEADER_SIGNATURE: [u8; 4] = *b"DKIF";

/// IVF file header. Fields are little-endian in the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IvfFileHeader {
    /// Always `DKIF`.
    pub signature: [u8; 4],
    /// Container version. Should be 0. Other values are accepted, as in C++.
    pub version: u16,
    /// Size of this header in bytes. Must be 32, the size of the file header.
    pub header_size: u16,
    /// Codec FourCC, for example `VP80`.
    pub fourcc: u32,
    /// Width in pixels.
    pub width: u16,
    /// Height in pixels.
    pub height: u16,
    /// Timebase denominator.
    pub timebase_denum: u32,
    /// Timebase numerator.
    pub timebase_num: u32,
    /// Number of frames in the file.
    pub num_frames: u32,
    /// Unused.
    pub unused: u32,
}

/// Header that precedes each frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IvfFrameHeader {
    /// Size of the frame in bytes, not counting this header.
    pub frame_size: u32,
    /// Presentation timestamp in units of the file's timebase.
    pub timestamp: u64,
}

/// One frame read by [`IvfParser::next_frame`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IvfFrame<'a> {
    pub header: IvfFrameHeader,
    /// The frame payload. Its length is `header.frame_size`.
    pub data: &'a [u8],
}

/// Reads frames from an IVF stream.
#[derive(Debug)]
pub struct IvfParser<'a> {
    stream: &'a [u8],
    file_header: IvfFileHeader,
}

impl<'a> IvfParser<'a> {
    /// Parses the file header at the start of `stream`.
    pub fn new(stream: &'a [u8]) -> Result<Self, Error> {
        let (header_bytes, rest) = stream
            .split_first_chunk::<IVF_FILE_HEADER_SIZE>()
            .ok_or(Error::EndOfData)?;
        let file_header = parse_file_header(header_bytes).ok_or(Error::EndOfData)?;

        if file_header.signature != IVF_HEADER_SIGNATURE {
            return Err(Error::InvalidIvfSignature);
        }
        if usize::from(file_header.header_size) != IVF_FILE_HEADER_SIZE {
            return Err(Error::InvalidIvfHeaderSize);
        }

        Ok(Self {
            stream: rest,
            file_header,
        })
    }

    /// Returns the file header parsed by [`IvfParser::new`].
    pub fn file_header(&self) -> &IvfFileHeader {
        &self.file_header
    }

    /// Returns the next frame, or `None` at the end of the stream or on a
    /// truncated frame.
    ///
    /// As in C++, a truncated frame consumes its frame header. A later call
    /// then reads from the position just after that header.
    pub fn next_frame(&mut self) -> Option<IvfFrame<'a>> {
        let (header_bytes, rest) = self.stream.split_first_chunk::<IVF_FRAME_HEADER_SIZE>()?;
        let header = parse_frame_header(header_bytes)?;
        self.stream = rest;

        let size = usize::try_from(header.frame_size).ok()?;
        let (data, after) = self.stream.split_at_checked(size)?;
        self.stream = after;

        Some(IvfFrame { header, data })
    }
}

fn parse_file_header(bytes: &[u8; IVF_FILE_HEADER_SIZE]) -> Option<IvfFileHeader> {
    let mut cursor = Cursor::new(bytes);
    Some(IvfFileHeader {
        signature: cursor.take::<4>()?,
        version: u16::from_le_bytes(cursor.take()?),
        header_size: u16::from_le_bytes(cursor.take()?),
        fourcc: u32::from_le_bytes(cursor.take()?),
        width: u16::from_le_bytes(cursor.take()?),
        height: u16::from_le_bytes(cursor.take()?),
        timebase_denum: u32::from_le_bytes(cursor.take()?),
        timebase_num: u32::from_le_bytes(cursor.take()?),
        num_frames: u32::from_le_bytes(cursor.take()?),
        unused: u32::from_le_bytes(cursor.take()?),
    })
}

fn parse_frame_header(bytes: &[u8; IVF_FRAME_HEADER_SIZE]) -> Option<IvfFrameHeader> {
    let mut cursor = Cursor::new(bytes);
    Some(IvfFrameHeader {
        frame_size: u32::from_le_bytes(cursor.take()?),
        timestamp: u64::from_le_bytes(cursor.take()?),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds an IVF file with the given frames. The header's `num_frames`
    /// field is set to the number of frames.
    fn build_ivf(frames: &[(u32, u64, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"DKIF");
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&0x3038_5056u32.to_le_bytes());
        out.extend_from_slice(&320u16.to_le_bytes());
        out.extend_from_slice(&240u16.to_le_bytes());
        out.extend_from_slice(&50u32.to_le_bytes());
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&(frames.len() as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        for (size, timestamp, data) in frames {
            out.extend_from_slice(&size.to_le_bytes());
            out.extend_from_slice(&timestamp.to_le_bytes());
            out.extend_from_slice(data);
        }
        out
    }

    #[test]
    fn parses_file_header_fields() {
        let file = build_ivf(&[]);
        let parser = IvfParser::new(&file).unwrap();
        let header = parser.file_header();
        assert_eq!(header.signature, IVF_HEADER_SIGNATURE);
        assert_eq!(header.version, 0);
        assert_eq!(usize::from(header.header_size), IVF_FILE_HEADER_SIZE);
        assert_eq!(header.fourcc, 0x3038_5056); // VP80
        assert_eq!(header.width, 320);
        assert_eq!(header.height, 240);
        assert_eq!(header.timebase_denum, 50);
        assert_eq!(header.timebase_num, 2);
        assert_eq!(header.num_frames, 0);
    }

    #[test]
    fn reads_frames_with_headers() {
        let file = build_ivf(&[(3, 0, &[1, 2, 3]), (2, 0x0102_0304_0506, &[9, 8])]);
        let mut parser = IvfParser::new(&file).unwrap();

        let first = parser.next_frame().unwrap();
        assert_eq!(first.header.frame_size, 3);
        assert_eq!(first.header.timestamp, 0);
        assert_eq!(first.data, &[1, 2, 3]);
        // The payload starts right after the file and frame headers.
        assert_eq!(
            first.data.as_ptr() as usize - file.as_ptr() as usize,
            32 + 12
        );

        let second = parser.next_frame().unwrap();
        assert_eq!(second.header.timestamp, 0x0102_0304_0506);
        assert_eq!(second.data, &[9, 8]);

        assert!(parser.next_frame().is_none());
    }

    #[test]
    fn rejects_bad_signature_and_header_size() {
        let mut file = build_ivf(&[]);
        file[0] = b'X';
        assert_eq!(
            IvfParser::new(&file).unwrap_err(),
            Error::InvalidIvfSignature
        );

        let mut file = build_ivf(&[]);
        file[6] = 31;
        assert_eq!(
            IvfParser::new(&file).unwrap_err(),
            Error::InvalidIvfHeaderSize
        );

        assert_eq!(IvfParser::new(&[0u8; 10]).unwrap_err(), Error::EndOfData);
    }

    #[test]
    fn truncated_frame_returns_none_and_consumes_its_header() {
        // The header claims 5 bytes but only 2 follow.
        let mut file = build_ivf(&[]);
        file.extend_from_slice(&5u32.to_le_bytes());
        file.extend_from_slice(&0u64.to_le_bytes());
        file.extend_from_slice(&[1, 2]);

        let mut parser = IvfParser::new(&file).unwrap();
        assert!(parser.next_frame().is_none());
        // The position is after the frame header, so the two payload bytes are
        // not a valid header.
        assert!(parser.next_frame().is_none());
    }
}
