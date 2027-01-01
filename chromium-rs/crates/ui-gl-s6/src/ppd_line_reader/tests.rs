// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the PPD line reader. The PPD and its gzip form are the data of
//! `ppd_line_reader_unittest.cc`.
//!
//! The gzip test data uses dynamic Huffman blocks, which the test decoder of
//! `net_http_s11` does not read. So the tests use [`FullInflate`], a complete
//! raw deflate decoder in the style of zlib's `puff.c`. It is slow, and it is
//! run on the whole input each time new input arrives, which is fine for these
//! small files.

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeTicks};
use net_http_s11::gzip_source_stream::{
    GzipSourceStreamEnv, Inflate, InflateFactory, InflateStep, Z_DATA_ERROR, Z_OK, Z_STREAM_END,
};

use super::*;

/// `kPpdMaxLineLength`.
const PPD_MAX_LINE_LENGTH: usize = 255;

const TEST_PPD: &str = r#"*PPD-Adobe: "4.3"
*%%%% PPD file for HP PSC 900 Series with CUPS.
*%%%% Created by the CUPS PPD Compiler CUPS v1.5.0.
*% (c) 2008 Copyright HP Development Company, LP
*FormatVersion: "4.3"
*FileVersion: "3.17.9"
*LanguageVersion: English
*LanguageEncoding: ISOLatin1
*PCFileName: "hp-psc_900_series.ppd"
*Product: "(HP PSC 900 All-in-one Printer)"
*Manufacturer: "HP"
*ModelName: "HP PSC 900 Series"
*ShortNickName: "HP PSC 900 Series"
*NickName: "HP PSC 900 Series, hpcups 3.17.9"
*PSVersion: "(3010.000) 0"
*LanguageLevel: "3"
*ColorDevice: True
*DefaultColorSpace: RGB
*FileSystem: False
*Throughput: "1"
*LandscapeOrientation: Plus90
*TTRasterizer: Type42
*% Driver-defined attributes...
*RequiresPageRegion All: True
*cupsEvenDuplex: True
*cupsBackSide: "Rotated"
*cupsFlipDuplex: True
*hpPrinterLanguage: "pcl3gui"
*hpPrinterPlatform: "dj970"
*HPMechOffset: "70"
*cupsModelName: "DESKJET 930"
*1284DeviceID: "MFG:HP;MDL:psc 900 series;DES:psc 900 series;"
*cupsVersion: 1.5
"#;

const TEST_PPD_GZIPPED: &[u8] = &[
    0x1f, 0x8b, 0x08, 0x08, 0xd9, 0x8c, 0xef, 0x59, 0x02, 0x03, 0x70, 0x70, 0x64, 0x67, 0x7a, 0x69,
    0x70, 0x70, 0x65, 0x64, 0x2e, 0x70, 0x70, 0x64, 0x00, 0x7d, 0x93, 0x51, 0x6f, 0xda, 0x30, 0x10,
    0xc7, 0xdf, 0xf9, 0x14, 0x16, 0xd2, 0x24, 0x40, 0x25, 0x0a, 0xd0, 0xa9, 0x85, 0x3e, 0xb5, 0x09,
    0x94, 0xae, 0x50, 0x2c, 0xc2, 0xf6, 0x5a, 0x99, 0xe4, 0x92, 0x78, 0x35, 0xb6, 0xe7, 0xd8, 0x6c,
    0xec, 0xd3, 0xef, 0x9c, 0x50, 0x60, 0x9b, 0xd4, 0x3c, 0xfe, 0xff, 0x77, 0xe7, 0xbb, 0xdf, 0x5d,
    0x7a, 0x94, 0xc6, 0xfd, 0xfb, 0x4c, 0x6d, 0x61, 0x42, 0xda, 0xd7, 0xc1, 0xa8, 0xdd, 0xea, 0x7d,
    0xc2, 0x8f, 0xa0, 0x4c, 0x72, 0x2e, 0x80, 0xe4, 0xca, 0x90, 0x39, 0x25, 0x34, 0x89, 0xc8, 0x38,
    0x0c, 0x49, 0x02, 0x86, 0x43, 0x45, 0x7e, 0x72, 0x5b, 0x92, 0xe8, 0x2b, 0x4d, 0x82, 0x63, 0x7c,
    0x64, 0x80, 0x59, 0xc8, 0xc8, 0xf6, 0x40, 0x6c, 0x09, 0xb5, 0x55, 0xd7, 0x88, 0xd4, 0x4e, 0x63,
    0x19, 0xd3, 0x28, 0xfb, 0x41, 0xf0, 0x39, 0x08, 0x7d, 0x0e, 0xe9, 0xa4, 0x5d, 0x32, 0x0c, 0xc3,
    0x5b, 0x8c, 0xd0, 0x07, 0xc3, 0x8b, 0xd2, 0xfa, 0x67, 0x62, 0xd8, 0x83, 0x50, 0x7a, 0x07, 0xd2,
    0xd6, 0xa9, 0x4c, 0x1e, 0xae, 0xc8, 0x82, 0xb6, 0x7a, 0x33, 0x65, 0x76, 0xcc, 0x7e, 0x03, 0x53,
    0x71, 0x25, 0x4f, 0xad, 0xce, 0xb0, 0xf4, 0x59, 0x1b, 0x05, 0x83, 0x9b, 0x60, 0x8c, 0xf2, 0x82,
    0xc9, 0xc2, 0xb1, 0xe2, 0x6c, 0x4d, 0x65, 0x21, 0x78, 0x55, 0x9e, 0x9d, 0xa9, 0x4c, 0x55, 0xc6,
    0x65, 0x31, 0x21, 0x4f, 0xc9, 0x6a, 0xc1, 0x2c, 0x97, 0x83, 0x56, 0x8f, 0x46, 0xbe, 0xde, 0x0b,
    0xdb, 0x79, 0x16, 0xa5, 0xee, 0xeb, 0x2a, 0x7d, 0xc5, 0x99, 0x5f, 0xab, 0x7a, 0xe6, 0x40, 0xeb,
    0x0c, 0x6b, 0x53, 0xa3, 0x32, 0x97, 0x5a, 0x8c, 0xe8, 0x5c, 0x60, 0xb9, 0x17, 0xa2, 0xcf, 0x65,
    0x5f, 0x49, 0x20, 0xd4, 0x70, 0x69, 0xc1, 0x74, 0x31, 0x76, 0xc9, 0xa4, 0xcb, 0x59, 0x6a, 0x9d,
    0x01, 0x83, 0x09, 0x73, 0xea, 0x35, 0x95, 0x81, 0x38, 0xbe, 0xf1, 0x1f, 0x57, 0xf4, 0x93, 0x52,
    0x19, 0xfb, 0xc2, 0xd3, 0xb7, 0x0f, 0x62, 0x3e, 0xb2, 0xaf, 0x48, 0xa9, 0x53, 0xa7, 0x2b, 0x72,
    0xa2, 0x41, 0x93, 0x33, 0xa2, 0xce, 0x28, 0x1c, 0x84, 0x41, 0x18, 0x86, 0x5d, 0x12, 0x5e, 0x80,
    0x5a, 0x78, 0xec, 0x9e, 0x20, 0x6a, 0x91, 0x12, 0xca, 0xe0, 0x1e, 0x78, 0x8a, 0xf5, 0x37, 0xc6,
    0x41, 0xab, 0x17, 0x43, 0xce, 0x9c, 0xb0, 0xb5, 0x93, 0x68, 0xe6, 0x8d, 0xf5, 0xe3, 0x43, 0x83,
    0x3f, 0x39, 0x54, 0x16, 0x76, 0x13, 0x32, 0x63, 0xa2, 0xc2, 0xd0, 0x4d, 0x69, 0x94, 0x2b, 0x4a,
    0xed, 0x3c, 0xa1, 0x41, 0xf3, 0x44, 0x56, 0xa5, 0x4c, 0xc3, 0x0a, 0xbb, 0x93, 0x16, 0x51, 0xfb,
    0x46, 0xa8, 0x70, 0xd5, 0x38, 0xc4, 0xf0, 0xcd, 0x9a, 0x61, 0xbe, 0xe1, 0xbf, 0x3d, 0xa1, 0xcd,
    0x41, 0xc3, 0xf5, 0xd0, 0x5f, 0x47, 0x6c, 0xf8, 0x1e, 0x4c, 0x3f, 0x83, 0x9c, 0x4b, 0xbc, 0x2a,
    0x66, 0xad, 0xe1, 0x5b, 0x67, 0x71, 0x0b, 0x01, 0x5e, 0xcf, 0x1a, 0x7e, 0x38, 0x6e, 0xa0, 0xa2,
    0xd8, 0xfa, 0x1a, 0x0a, 0xac, 0xe8, 0x17, 0xf0, 0xde, 0xad, 0x9f, 0x7e, 0xba, 0x07, 0x19, 0x3b,
    0x2d, 0xe0, 0xd7, 0xa5, 0xfa, 0xc0, 0xd2, 0xb7, 0x84, 0x67, 0x9e, 0xdb, 0x5a, 0x59, 0x7f, 0xaf,
    0xed, 0xc6, 0x98, 0x09, 0xae, 0xff, 0x0e, 0x2f, 0xf5, 0x71, 0x8f, 0xef, 0x88, 0x30, 0x47, 0xa7,
    0x62, 0x54, 0x38, 0xde, 0xbe, 0x70, 0xa9, 0x60, 0x16, 0xff, 0x10, 0x9c, 0xbf, 0x9d, 0x7d, 0x1f,
    0xdf, 0x78, 0xa6, 0x73, 0xba, 0x84, 0xb4, 0x5c, 0xe5, 0x79, 0x05, 0x9e, 0x41, 0xad, 0xf9, 0x37,
    0x2e, 0x17, 0x1f, 0x4f, 0x93, 0xe7, 0x2f, 0xd3, 0x0d, 0x19, 0x8f, 0xbc, 0x3b, 0x18, 0xde, 0x5e,
    0x37, 0xc0, 0x9f, 0x62, 0x34, 0x97, 0xb3, 0xc7, 0xc9, 0x9c, 0xde, 0x2d, 0xe3, 0xc5, 0x04, 0x2f,
    0xb0, 0x5e, 0x6d, 0x73, 0x81, 0x77, 0x98, 0xf6, 0xaf, 0x74, 0x2c, 0x7e, 0xda, 0x30, 0xfe, 0x60,
    0xad, 0x3f, 0xe6, 0x78, 0x79, 0x4f, 0xd4, 0x03, 0x00, 0x00,
];

/// A clock of fixed time. The reader does not time anything in these tests.
#[derive(Default)]
struct FixedClock;

impl Clock for FixedClock {
    fn now(&self) -> Time {
        Time::UNIX_EPOCH
    }

    fn now_ticks(&self) -> TimeTicks {
        TimeTicks::default()
    }
}

fn env() -> GzipSourceStreamEnv {
    GzipSourceStreamEnv {
        inflate_factory: Rc::new(FullInflateFactory),
        clock: Rc::new(FixedClock),
        clock_is_high_resolution: false,
        histograms: Histograms::default(),
    }
}

/// Why a decode stopped: the input ended early, or the data is invalid.
enum Fail {
    NeedMore,
    Data,
}

/// The bits of a raw deflate stream, least significant first.
struct BitReader<'a> {
    data: &'a [u8],
    /// The position of the next bit.
    pos: usize,
}

impl BitReader<'_> {
    fn bits(&mut self, count: u32) -> Result<u32, Fail> {
        let mut value = 0u32;
        for i in 0..count {
            let byte = *self.data.get(self.pos >> 3).ok_or(Fail::NeedMore)?;
            value |= u32::from((byte >> (self.pos & 7)) & 1) << i;
            self.pos += 1;
        }
        Ok(value)
    }

    fn align(&mut self) {
        self.pos = (self.pos + 7) & !7;
    }
}

const MAX_BITS: usize = 15;

/// A canonical Huffman code: `puff.c`'s `struct huffman`.
struct Huffman {
    count: [u16; MAX_BITS + 1],
    symbol: Vec<u16>,
}

impl Huffman {
    fn new(lengths: &[u16]) -> Result<Self, Fail> {
        let mut count = [0u16; MAX_BITS + 1];
        for &len in lengths {
            let slot = count.get_mut(usize::from(len)).ok_or(Fail::Data)?;
            *slot += 1;
        }
        // An over-subscribed code is invalid. An incomplete one is allowed.
        let mut left: i32 = 1;
        for &entries in &count[1..] {
            left <<= 1;
            left -= i32::from(entries);
            if left < 0 {
                return Err(Fail::Data);
            }
        }
        let mut offs = [0usize; MAX_BITS + 1];
        for len in 1..MAX_BITS {
            offs[len + 1] = offs[len] + usize::from(count[len]);
        }
        let mut symbol = vec![0u16; lengths.len()];
        for (sym, &len) in lengths.iter().enumerate() {
            if len != 0 {
                let offset = offs.get_mut(usize::from(len)).ok_or(Fail::Data)?;
                *symbol.get_mut(*offset).ok_or(Fail::Data)? =
                    u16::try_from(sym).map_err(|_| Fail::Data)?;
                *offset += 1;
            }
        }
        Ok(Self { count, symbol })
    }

    /// Decodes one symbol, reading one bit at a time.
    fn decode(&self, bits: &mut BitReader) -> Result<u16, Fail> {
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: i32 = 0;
        for len in 1..=MAX_BITS {
            code |= i32::try_from(bits.bits(1)?).map_err(|_| Fail::Data)?;
            let count = i32::from(self.count[len]);
            if code - count < first {
                let slot = usize::try_from(index + (code - first)).map_err(|_| Fail::Data)?;
                return self.symbol.get(slot).copied().ok_or(Fail::Data);
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        Err(Fail::Data)
    }
}

const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LENGTH_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];
/// The order of the code length code lengths in a dynamic block.
const CODE_LENGTH_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

fn table_value<T: Copy>(table: &[T], index: usize) -> Result<T, Fail> {
    table.get(index).copied().ok_or(Fail::Data)
}

/// Decodes the literals and matches of one Huffman-coded block.
fn decode_codes(
    bits: &mut BitReader,
    out: &mut Vec<u8>,
    literals: &Huffman,
    distances: &Huffman,
) -> Result<(), Fail> {
    loop {
        let symbol = literals.decode(bits)?;
        match symbol {
            0..=255 => out.push(u8::try_from(symbol).map_err(|_| Fail::Data)?),
            256 => return Ok(()),
            257..=285 => {
                let index = usize::from(symbol - 257);
                let extra = bits.bits(u32::from(table_value(&LENGTH_EXTRA, index)?))?;
                let length = usize::from(table_value(&LENGTH_BASE, index)?) + extra as usize;
                let dist_symbol = usize::from(distances.decode(bits)?);
                let extra = bits.bits(u32::from(table_value(&DIST_EXTRA, dist_symbol)?))?;
                let distance = usize::from(table_value(&DIST_BASE, dist_symbol)?) + extra as usize;
                if distance > out.len() {
                    return Err(Fail::Data);
                }
                for _ in 0..length {
                    let byte = out[out.len() - distance];
                    out.push(byte);
                }
            }
            _ => return Err(Fail::Data),
        }
    }
}

/// Decodes the blocks of a raw deflate stream up to the last one.
fn inflate_blocks(bits: &mut BitReader, out: &mut Vec<u8>) -> Result<(), Fail> {
    loop {
        let last = bits.bits(1)? == 1;
        match bits.bits(2)? {
            0 => {
                bits.align();
                let len = bits.bits(16)?;
                let nlen = bits.bits(16)?;
                if len != !nlen & 0xffff {
                    return Err(Fail::Data);
                }
                for _ in 0..len {
                    out.push(u8::try_from(bits.bits(8)?).map_err(|_| Fail::Data)?);
                }
            }
            1 => {
                let literal_lengths: Vec<u16> = (0..288u16)
                    .map(|symbol| match symbol {
                        0..=143 => 8,
                        144..=255 => 9,
                        256..=279 => 7,
                        _ => 8,
                    })
                    .collect();
                let literals = Huffman::new(&literal_lengths)?;
                let distances = Huffman::new(&[5u16; 30])?;
                decode_codes(bits, out, &literals, &distances)?;
            }
            2 => {
                let nlen = bits.bits(5)? as usize + 257;
                let ndist = bits.bits(5)? as usize + 1;
                let ncode = bits.bits(4)? as usize + 4;
                if nlen > 286 || ndist > 30 {
                    return Err(Fail::Data);
                }
                let mut code_lengths = [0u16; 19];
                for &slot in CODE_LENGTH_ORDER.iter().take(ncode) {
                    *code_lengths.get_mut(slot).ok_or(Fail::Data)? = bits.bits(3)? as u16;
                }
                let code_length_code = Huffman::new(&code_lengths)?;
                let total = nlen + ndist;
                let mut lengths = vec![0u16; total];
                let mut index = 0;
                while index < total {
                    let symbol = code_length_code.decode(bits)?;
                    match symbol {
                        0..=15 => {
                            *lengths.get_mut(index).ok_or(Fail::Data)? = symbol;
                            index += 1;
                        }
                        16 => {
                            let previous = index
                                .checked_sub(1)
                                .and_then(|i| lengths.get(i).copied())
                                .ok_or(Fail::Data)?;
                            let repeat = 3 + bits.bits(2)? as usize;
                            lengths
                                .get_mut(index..index + repeat)
                                .ok_or(Fail::Data)?
                                .fill(previous);
                            index += repeat;
                        }
                        17 | 18 => {
                            let repeat = if symbol == 17 {
                                3 + bits.bits(3)? as usize
                            } else {
                                11 + bits.bits(7)? as usize
                            };
                            lengths
                                .get_mut(index..index + repeat)
                                .ok_or(Fail::Data)?
                                .fill(0);
                            index += repeat;
                        }
                        _ => return Err(Fail::Data),
                    }
                }
                let literals = Huffman::new(lengths.get(..nlen).ok_or(Fail::Data)?)?;
                let distances = Huffman::new(lengths.get(nlen..).ok_or(Fail::Data)?)?;
                decode_codes(bits, out, &literals, &distances)?;
            }
            _ => return Err(Fail::Data),
        }
        if last {
            return Ok(());
        }
    }
}

/// Decodes the raw deflate stream at the start of `data`. Returns the output,
/// and the number of bytes that the stream uses.
fn inflate_raw(data: &[u8]) -> Result<(Vec<u8>, usize), Fail> {
    let mut bits = BitReader { data, pos: 0 };
    let mut out = Vec::new();
    inflate_blocks(&mut bits, &mut out)?;
    Ok((out, bits.pos.div_ceil(8)))
}

/// A zlib-like raw inflate for the tests. It keeps all input until the stream
/// has ended, then gives the output in the calls that follow. Only the bytes of
/// the stream count as consumed, so the trailer is left for the caller, as zlib
/// leaves it.
#[derive(Default)]
struct FullInflate {
    /// All input given so far, until the stream is decoded.
    buffered: Vec<u8>,
    /// The output of the whole stream, once it is decoded.
    decoded: Option<Vec<u8>>,
    /// How many bytes of `decoded` have been given to the caller.
    delivered: usize,
    /// The error of a failed decode, which repeats.
    error: Option<i32>,
}

impl Inflate for FullInflate {
    fn inflate(&mut self, input: &[u8], output: &mut [u8]) -> InflateStep {
        if let Some(ret) = self.error {
            return InflateStep {
                ret,
                consumed: 0,
                produced: 0,
            };
        }
        let mut consumed = 0;
        if self.decoded.is_none() {
            let before = self.buffered.len();
            self.buffered.extend_from_slice(input);
            match inflate_raw(&self.buffered) {
                Ok((out, used)) => {
                    // The bytes of earlier calls were all taken, and the
                    // stream ends after them, so this is never negative.
                    consumed = used.saturating_sub(before).min(input.len());
                    self.decoded = Some(out);
                }
                Err(Fail::NeedMore) => {
                    return InflateStep {
                        ret: Z_OK,
                        consumed: input.len(),
                        produced: 0,
                    };
                }
                Err(Fail::Data) => {
                    self.error = Some(Z_DATA_ERROR);
                    return InflateStep {
                        ret: Z_DATA_ERROR,
                        consumed: 0,
                        produced: 0,
                    };
                }
            }
        }
        let decoded = self.decoded.as_deref().unwrap_or_default();
        let produced = (decoded.len() - self.delivered).min(output.len());
        let chunk = decoded
            .get(self.delivered..self.delivered + produced)
            .unwrap_or_default();
        output[..produced].copy_from_slice(chunk);
        self.delivered += produced;
        let ret = if self.delivered == decoded.len() {
            Z_STREAM_END
        } else {
            Z_OK
        };
        InflateStep {
            ret,
            consumed,
            produced,
        }
    }

    fn reset(&mut self) -> i32 {
        *self = Self::default();
        Z_OK
    }
}

/// Makes [`FullInflate`] for raw deflate. zlib's `Z_STREAM_ERROR` is returned
/// for the zlib wrapper, which the tests do not use.
struct FullInflateFactory;

impl InflateFactory for FullInflateFactory {
    fn create(&self, raw_deflate: bool) -> Result<Box<dyn Inflate>, i32> {
        if raw_deflate {
            Ok(Box::new(FullInflate::default()))
        } else {
            Err(-2)
        }
    }
}

/// The lines of `TEST_PPD` that a reader with `max_line_length` returns.
fn expected_lines(max_line_length: usize) -> Vec<&'static str> {
    TEST_PPD
        .split('\n')
        .filter(|line| !line.is_empty() && line.len() <= max_line_length)
        .collect()
}

/// Reads `contents` line by line and checks each line against `expected`.
fn run_test(contents: &[u8], max_line_length: usize, expected: &[&str]) {
    let mut reader = create(contents, max_line_length, env());
    let mut actual = Vec::new();
    for expected_line in expected {
        assert!(reader.next_line(&mut actual));
        assert_eq!(actual, expected_line.as_bytes());
    }
    assert!(!reader.next_line(&mut actual));
}

#[test]
fn empty() {
    run_test(b"", PPD_MAX_LINE_LENGTH, &[]);
}

#[test]
fn simple_ppd() {
    run_test(
        TEST_PPD.as_bytes(),
        PPD_MAX_LINE_LENGTH,
        &expected_lines(PPD_MAX_LINE_LENGTH),
    );
}

#[test]
fn simple_ppd_gzipped() {
    run_test(
        TEST_PPD_GZIPPED,
        PPD_MAX_LINE_LENGTH,
        &expected_lines(PPD_MAX_LINE_LENGTH),
    );
}

#[test]
fn skip_long_lines() {
    // 35 characters is about the median line length in the sample data.
    run_test(TEST_PPD.as_bytes(), 35, &expected_lines(35));
}

#[test]
fn skip_long_lines_gzipped() {
    run_test(TEST_PPD_GZIPPED, 35, &expected_lines(35));
}

#[test]
fn corrupt_gzip_data() {
    let mut gzipped = TEST_PPD_GZIPPED.to_vec();
    // Corrupt the contents by zeroing out most of it after the header.
    for byte in gzipped.iter_mut().skip(50) {
        *byte = 0;
    }
    let mut reader = create(&gzipped, PPD_MAX_LINE_LENGTH, env());
    // Read as far as we can before the gzip stream gives up.
    let mut unused = Vec::new();
    while reader.next_line(&mut unused) {}
    assert!(reader.error());

    // The same for remaining_content().
    let mut reader = create(&gzipped, PPD_MAX_LINE_LENGTH, env());
    reader.remaining_content();
    assert!(reader.error());
}

#[test]
fn simple_ppd_contains_magic_number() {
    assert!(contains_magic_number(
        TEST_PPD.as_bytes(),
        PPD_MAX_LINE_LENGTH,
        env()
    ));
}

#[test]
fn gzipped_ppd_contains_magic_number() {
    assert!(contains_magic_number(
        TEST_PPD_GZIPPED,
        PPD_MAX_LINE_LENGTH,
        env()
    ));
}

#[test]
fn invalid_ppd_magic_number() {
    assert!(!contains_magic_number(
        b"*%%%% PPD file for HP PSC 900 Series with CUPS.",
        PPD_MAX_LINE_LENGTH,
        env()
    ));
    assert!(!contains_magic_number(
        b"MZ this is fake exe file",
        PPD_MAX_LINE_LENGTH,
        env()
    ));
    assert!(!contains_magic_number(
        b"PK this is a fake zip file",
        PPD_MAX_LINE_LENGTH,
        env()
    ));
}

#[test]
fn reject_file_starting_with_newline() {
    assert!(!contains_magic_number(
        b"\n*PPD-Adobe: \"4.3\"",
        PPD_MAX_LINE_LENGTH,
        env()
    ));
    assert!(!contains_magic_number(
        b"\r*PPD-Adobe: \"4.3\"",
        PPD_MAX_LINE_LENGTH,
        env()
    ));
}

#[test]
fn remaining_content_for_gzipped_data() {
    // The max line length does not matter for remaining_content().
    let mut reader = create(TEST_PPD_GZIPPED, 30, env());
    assert_eq!(reader.remaining_content(), TEST_PPD.as_bytes());
    assert!(!reader.error());

    // At the end, there is nothing more to read.
    let mut unused = Vec::new();
    assert!(!reader.next_line(&mut unused));
}

#[test]
fn remaining_content_for_uncompressed_data() {
    let mut reader = create(TEST_PPD.as_bytes(), 30, env());
    assert_eq!(reader.remaining_content(), TEST_PPD.as_bytes());
    assert!(!reader.error());

    let mut unused = Vec::new();
    assert!(!reader.next_line(&mut unused));
}
