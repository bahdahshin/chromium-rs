// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Four-character box type codes, after `media/formats/mp4/fourccs.h`.
//!
//! The C++ enum has some values only when a build flag is set. All of them
//! are defined here, because the flags are not part of this crate. The
//! values are the same, so a caller that never sees a flagged box type
//! gets the same results.

/// A four-character code, stored as a big-endian `u32`, such as `"moov"`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FourCc(pub u32);

impl FourCc {
    pub const NULL: FourCc = FourCc(0);
    pub const AC3: FourCc = FourCc(0x61632d33); // "ac-3"
    pub const DAC3: FourCc = FourCc(0x64616333); // "dac3"
    pub const EAC3: FourCc = FourCc(0x65632d33); // "ec-3"
    pub const DEC3: FourCc = FourCc(0x64656333); // "dec3"
    pub const AC4: FourCc = FourCc(0x61632d34); // "ac-4"
    pub const DAC4: FourCc = FourCc(0x64616334); // "dac4"
    pub const AV01: FourCc = FourCc(0x61763031); // "av01"
    pub const AV1C: FourCc = FourCc(0x61763143); // "av1C"
    pub const AV02: FourCc = FourCc(0x61763032); // "av02"
    /// `av2C`: the out-of-band AV2 codec configuration box.
    pub const AV2C: FourCc = FourCc(0x61763243);
    /// `av2c`: the in-band AV2 codec configuration box. Only the case of the
    /// last character differs from [`FourCc::AV2C`].
    pub const AV2C_INBAND: FourCc = FourCc(0x61763263);
    /// `av2E`: the out-of-band AV2 sample entry.
    pub const AV2E: FourCc = FourCc(0x61763245);
    /// `av2e`: the in-band AV2 sample entry.
    pub const AV2E_INBAND: FourCc = FourCc(0x61763265);
    pub const AVC1: FourCc = FourCc(0x61766331);
    pub const AVC3: FourCc = FourCc(0x61766333);
    pub const AVCC: FourCc = FourCc(0x61766343);
    pub const BLOC: FourCc = FourCc(0x626C6F63);
    pub const BTRT: FourCc = FourCc(0x62747274);
    pub const CBCS: FourCc = FourCc(0x63626373);
    pub const CENC: FourCc = FourCc(0x63656e63);
    pub const CLLI: FourCc = FourCc(0x636c6c69);
    pub const COLL: FourCc = FourCc(0x436f4c4c); // "CoLL"
    pub const CO64: FourCc = FourCc(0x636f3634);
    pub const COLR: FourCc = FourCc(0x636f6c72);
    pub const CTTS: FourCc = FourCc(0x63747473);
    pub const DFLA: FourCc = FourCc(0x64664c61); // "dfLa"
    pub const DINF: FourCc = FourCc(0x64696e66);
    pub const DOPS: FourCc = FourCc(0x644f7073); // "dOps"
    pub const DVA1: FourCc = FourCc(0x64766131);
    pub const DVAV: FourCc = FourCc(0x64766176);
    pub const DVCC: FourCc = FourCc(0x64766343);
    pub const DVVC: FourCc = FourCc(0x64767643);
    pub const DVH1: FourCc = FourCc(0x64766831);
    pub const DVHE: FourCc = FourCc(0x64766865);
    pub const DAV1: FourCc = FourCc(0x64617631);
    pub const DREF: FourCc = FourCc(0x64726566);
    pub const EDTS: FourCc = FourCc(0x65647473);
    pub const EMSG: FourCc = FourCc(0x656d7367);
    pub const ELST: FourCc = FourCc(0x656c7374);
    pub const ENCA: FourCc = FourCc(0x656e6361);
    pub const ENCV: FourCc = FourCc(0x656e6376);
    pub const ESDS: FourCc = FourCc(0x65736473);
    pub const FLAC: FourCc = FourCc(0x664c6143); // "fLaC"
    pub const FREE: FourCc = FourCc(0x66726565);
    pub const FRMA: FourCc = FourCc(0x66726d61);
    pub const FTYP: FourCc = FourCc(0x66747970);
    pub const HDLR: FourCc = FourCc(0x68646c72);
    pub const HINT: FourCc = FourCc(0x68696e74);
    pub const HEV1: FourCc = FourCc(0x68657631);
    pub const HVC1: FourCc = FourCc(0x68766331);
    pub const HVCC: FourCc = FourCc(0x68766343);
    pub const IACB: FourCc = FourCc(0x69616362);
    pub const IAMF: FourCc = FourCc(0x69616d66);
    pub const ID32: FourCc = FourCc(0x49443332);
    pub const IODS: FourCc = FourCc(0x696f6473);
    pub const ISO2: FourCc = FourCc(0x69736f32);
    pub const ISO6: FourCc = FourCc(0x69736f36);
    pub const ISOM: FourCc = FourCc(0x69736f6d);
    pub const IT35: FourCc = FourCc(0x69743335);
    pub const MDAT: FourCc = FourCc(0x6d646174);
    pub const MDCV: FourCc = FourCc(0x6d646376);
    pub const MDHD: FourCc = FourCc(0x6d646864);
    pub const MDIA: FourCc = FourCc(0x6d646961);
    pub const MECO: FourCc = FourCc(0x6d65636f);
    pub const MEHD: FourCc = FourCc(0x6d656864);
    pub const META: FourCc = FourCc(0x6d657461);
    pub const MFHD: FourCc = FourCc(0x6d666864);
    pub const MFRA: FourCc = FourCc(0x6d667261);
    pub const MFRO: FourCc = FourCc(0x6d66726f);
    pub const MHM1: FourCc = FourCc(0x6d686d31);
    pub const MHA1: FourCc = FourCc(0x6d686131);
    pub const MINF: FourCc = FourCc(0x6d696e66);
    pub const MOOF: FourCc = FourCc(0x6d6f6f66);
    pub const MOOV: FourCc = FourCc(0x6d6f6f76);
    pub const MP41: FourCc = FourCc(0x6d703431);
    pub const MP4A: FourCc = FourCc(0x6d703461);
    pub const MP4V: FourCc = FourCc(0x6d703476);
    pub const MVEX: FourCc = FourCc(0x6d766578);
    pub const MVHD: FourCc = FourCc(0x6d766864);
    pub const NCLX: FourCc = FourCc(0x6e636c78);
    pub const OPUS: FourCc = FourCc(0x4f707573); // "Opus"
    pub const PASP: FourCc = FourCc(0x70617370);
    pub const PDIN: FourCc = FourCc(0x7064696e);
    pub const PRFT: FourCc = FourCc(0x70726674);
    pub const PSSH: FourCc = FourCc(0x70737368);
    pub const RNDR: FourCc = FourCc(0x726e6472);
    pub const SAIO: FourCc = FourCc(0x7361696f);
    pub const SAIZ: FourCc = FourCc(0x7361697a);
    pub const SBGP: FourCc = FourCc(0x73626770);
    pub const SBTL: FourCc = FourCc(0x7362746c);
    pub const SCHI: FourCc = FourCc(0x73636869);
    pub const SCHM: FourCc = FourCc(0x7363686d);
    pub const SDTP: FourCc = FourCc(0x73647470);
    pub const SEIG: FourCc = FourCc(0x73656967);
    pub const SENC: FourCc = FourCc(0x73656e63);
    pub const SGPD: FourCc = FourCc(0x73677064);
    pub const SIDX: FourCc = FourCc(0x73696478);
    pub const SINF: FourCc = FourCc(0x73696e66);
    pub const SKIP: FourCc = FourCc(0x736b6970);
    pub const SMDM: FourCc = FourCc(0x536d446d); // "SmDm"
    pub const SMHD: FourCc = FourCc(0x736d6864);
    pub const SOUN: FourCc = FourCc(0x736f756e);
    pub const SSIX: FourCc = FourCc(0x73736978);
    pub const STBL: FourCc = FourCc(0x7374626c);
    pub const STCO: FourCc = FourCc(0x7374636f);
    pub const STSC: FourCc = FourCc(0x73747363);
    pub const STSD: FourCc = FourCc(0x73747364);
    pub const STSS: FourCc = FourCc(0x73747373);
    pub const STSZ: FourCc = FourCc(0x7374737a);
    pub const STTS: FourCc = FourCc(0x73747473);
    pub const STYP: FourCc = FourCc(0x73747970);
    pub const SUBT: FourCc = FourCc(0x73756274);
    pub const TENC: FourCc = FourCc(0x74656e63);
    pub const TEXT: FourCc = FourCc(0x74657874);
    pub const TFDT: FourCc = FourCc(0x74666474);
    pub const TFRA: FourCc = FourCc(0x74667261);
    pub const TFHD: FourCc = FourCc(0x74666864);
    pub const TKHD: FourCc = FourCc(0x746b6864);
    pub const TRAF: FourCc = FourCc(0x74726166);
    pub const TRAK: FourCc = FourCc(0x7472616b);
    pub const TREX: FourCc = FourCc(0x74726578);
    pub const TREF: FourCc = FourCc(0x74726566);
    pub const TRUN: FourCc = FourCc(0x7472756e);
    pub const UDTA: FourCc = FourCc(0x75647461);
    pub const URL: FourCc = FourCc(0x75726c20); // "url "
    pub const UUID: FourCc = FourCc(0x75756964);
    pub const VIDE: FourCc = FourCc(0x76696465);
    pub const VMHD: FourCc = FourCc(0x766d6864);
    pub const VP09: FourCc = FourCc(0x76703039);
    pub const VPCC: FourCc = FourCc(0x76706343);
    pub const WIDE: FourCc = FourCc(0x77696465);
    pub const DTSC: FourCc = FourCc(0x64747363); // "dtsc"
    pub const DTSE: FourCc = FourCc(0x64747365); // "dtse"
    pub const DTSX: FourCc = FourCc(0x64747378); // "dtsx"
    pub const DDTS: FourCc = FourCc(0x64647473); // "ddts"
    pub const UDTS: FourCc = FourCc(0x75647473); // "udts"
    pub const ST3D: FourCc = FourCc(0x73743364); // "st3d"
    pub const SV3D: FourCc = FourCc(0x73763364); // "sv3d"
    pub const SVHD: FourCc = FourCc(0x73766864); // "svhd"
    pub const PROJ: FourCc = FourCc(0x70726f6a); // "proj"
    pub const PRHD: FourCc = FourCc(0x70726864); // "prhd"
    pub const EQUI: FourCc = FourCc(0x65717569); // "equi"
    pub const CBMP: FourCc = FourCc(0x63626d70); // "cbmp"
    pub const MSHP: FourCc = FourCc(0x6d736870); // "mshp"
    pub const YTMP: FourCc = FourCc(0x79746d70); // "ytmp"
    pub const MESH: FourCc = FourCc(0x6d657368); // "mesh"
    pub const DFL8: FourCc = FourCc(0x64666c38); // "dfl8"
    pub const RAW: FourCc = FourCc(0x72617720); // "raw "
}

/// Returns the code as text, such as `"moov"`.
///
/// If any of the first four bytes is not printable ASCII (`0x20` to `0x7e`),
/// returns the value in hex instead, such as `"0x1b000000"`.
pub fn fourcc_to_string(fourcc: FourCc) -> String {
    let bytes = fourcc.0.to_be_bytes();
    if bytes.iter().all(|&b| b > 0x1f && b < 0x7f) {
        bytes.iter().map(|&b| char::from(b)).collect()
    } else {
        format!("0x{:x}", fourcc.0)
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn printable_codes_are_text() {
        assert_eq!(fourcc_to_string(FourCc::MOOV), "moov");
        assert_eq!(fourcc_to_string(FourCc::URL), "url ");
    }

    #[test]
    fn non_printable_codes_are_hex() {
        assert_eq!(fourcc_to_string(FourCc::NULL), "0x0");
        assert_eq!(fourcc_to_string(FourCc(0x1b000000)), "0x1b000000");
        assert_eq!(fourcc_to_string(FourCc(0x61620080)), "0x61620080");
    }

    #[test]
    fn inband_and_out_of_band_codes_differ() {
        assert_ne!(FourCc::AV2C, FourCc::AV2C_INBAND);
        assert_ne!(FourCc::AV2E, FourCc::AV2E_INBAND);
    }
}
