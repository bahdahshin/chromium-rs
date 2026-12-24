// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Four character box types, after `media/formats/mp4/fourccs.h`.

/// A four character code. Stored as a big endian `u32`, the same as the
/// C++ `mp4::FourCC` values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FourCc(pub u32);

impl FourCc {
    /// Builds a code from its four ASCII bytes.
    pub const fn new(bytes: [u8; 4]) -> Self {
        Self(u32::from_be_bytes(bytes))
    }
}

pub const FOURCC_MDAT: FourCc = FourCc::new(*b"mdat");
pub const FOURCC_MDIA: FourCc = FourCc::new(*b"mdia");
pub const FOURCC_MFHD: FourCc = FourCc::new(*b"mfhd");
pub const FOURCC_MFRA: FourCc = FourCc::new(*b"mfra");
pub const FOURCC_MFRO: FourCc = FourCc::new(*b"mfro");
pub const FOURCC_MOOF: FourCc = FourCc::new(*b"moof");
pub const FOURCC_MOOV: FourCc = FourCc::new(*b"moov");
pub const FOURCC_MVEX: FourCc = FourCc::new(*b"mvex");
pub const FOURCC_TFDT: FourCc = FourCc::new(*b"tfdt");
pub const FOURCC_TFHD: FourCc = FourCc::new(*b"tfhd");
pub const FOURCC_TFRA: FourCc = FourCc::new(*b"tfra");
pub const FOURCC_TRAF: FourCc = FourCc::new(*b"traf");
pub const FOURCC_TRAK: FourCc = FourCc::new(*b"trak");
pub const FOURCC_TRUN: FourCc = FourCc::new(*b"trun");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_cpp_constants() {
        assert_eq!(FOURCC_MDAT.0, 0x6d64_6174);
        assert_eq!(FOURCC_MOOV.0, 0x6d6f_6f76);
        assert_eq!(FOURCC_TRUN.0, 0x7472_756e);
        assert_eq!(FOURCC_TFRA.0, 0x7466_7261);
    }
}
