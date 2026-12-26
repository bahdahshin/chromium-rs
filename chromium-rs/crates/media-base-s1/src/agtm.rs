// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/agtm.h` and `media/base/agtm.cc`.
//!
//! The AGTM payload is parsed by Skia's `skhdr::AdaptiveGlobalToneMap::parse`,
//! which is not ported. The caller supplies it as an
//! [`SkHdrAgtmParser`]. `parse_old_syntax` is the state of the
//! `kHdrAgtmParseOldSyntax` feature, passed in for the same reason.

use ui_gfx_s5::hdr_metadata::{HdrMetadata, SkHdrAgtmParser};

/// `kAgtmPrefix`: country code (US), terminal provider code (SMPTE) and
/// terminal provider oriented code (DMCVT Application #5).
const AGTM_PREFIX: [u8; 5] = [0xB5, 0x00, 0x90, 0x00, 0x01];

/// The country code of [`AGTM_PREFIX`].
const AGTM_COUNTRY_CODE: u8 = AGTM_PREFIX[0];

/// `media::MatchesAgtmT35`.
pub fn matches_agtm_t35(t35_prefix: &[u8]) -> bool {
    t35_prefix == AGTM_PREFIX
}

/// `GetAgtmFromT35WithCountryCode`: the serialized AGTM after the prefix, when
/// the country code and the rest of the prefix match.
fn get_agtm_from_t35_with_country_code(
    t35_country_code: u8,
    t35_payload_without_country_code: &[u8],
) -> Option<&[u8]> {
    if t35_country_code != AGTM_COUNTRY_CODE {
        return None;
    }
    let expected_prefix = AGTM_PREFIX.get(1..)?;
    let prefix = t35_payload_without_country_code.get(..expected_prefix.len())?;
    if prefix != expected_prefix {
        return None;
    }
    t35_payload_without_country_code.get(prefix.len()..)
}

/// `GetAgtmFromT35`: the serialized AGTM after the prefix, when the whole
/// prefix matches.
fn get_agtm_from_t35(t35_payload: &[u8]) -> Option<&[u8]> {
    let prefix = t35_payload.get(..AGTM_PREFIX.len())?;
    if prefix != AGTM_PREFIX {
        return None;
    }
    t35_payload.get(prefix.len()..)
}

/// `media::SetAgtmFromT35WithCountryCode`.
pub fn set_agtm_from_t35_with_country_code(
    hdr_metadata: &mut HdrMetadata,
    parser: &dyn SkHdrAgtmParser,
    parse_old_syntax: bool,
    t35_country_code: u8,
    t35_payload_without_country_code: &[u8],
) {
    if let Some(agtm) =
        get_agtm_from_t35_with_country_code(t35_country_code, t35_payload_without_country_code)
    {
        hdr_metadata.set_serialized_agtm(agtm, parser, parse_old_syntax);
    }
}

/// `media::SetAgtmFromT35`.
pub fn set_agtm_from_t35(
    hdr_metadata: &mut HdrMetadata,
    parser: &dyn SkHdrAgtmParser,
    parse_old_syntax: bool,
    t35_payload: &[u8],
) {
    if let Some(agtm) = get_agtm_from_t35(t35_payload) {
        hdr_metadata.set_serialized_agtm(agtm, parser, parse_old_syntax);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A parser that accepts nothing, so the old-syntax path decides the
    /// result. The reference white is 100 nits.
    struct RejectingParser;

    impl SkHdrAgtmParser for RejectingParser {
        fn parse(
            &self,
            _data: &[u8],
        ) -> Option<chromium_mojom::skia::public::mojom::hdr_metadata::SkHdrAdaptiveGlobalToneMap>
        {
            None
        }
        fn default_hdr_reference_white(&self) -> f32 {
            100.0
        }
    }

    // The tests run with the `kHdrAgtmParseOldSyntax` feature on.
    const OLD_SYNTAX: bool = true;

    #[test]
    fn matches_prefix() {
        assert!(matches_agtm_t35(&AGTM_PREFIX));
        assert!(!matches_agtm_t35(&AGTM_PREFIX[..4]));
        assert!(!matches_agtm_t35(&[0xB5, 0x00, 0x90, 0x00, 0x02]));
    }

    #[test]
    fn has_metadata() {
        let data = [0xB5, 0x00, 0x90, 0x00, 0x01, 0x00, 0x80, 0x07, 0xd0];
        let mut hdr_metadata = HdrMetadata::default();
        set_agtm_from_t35(&mut hdr_metadata, &RejectingParser, OLD_SYNTAX, &data);
        assert!(hdr_metadata.has_agtm());
    }

    #[test]
    fn has_metadata_with_country_code() {
        let data = [0x00, 0x90, 0x00, 0x01, 0x00, 0x80, 0x07, 0xd0];
        let mut hdr_metadata = HdrMetadata::default();
        set_agtm_from_t35_with_country_code(
            &mut hdr_metadata,
            &RejectingParser,
            OLD_SYNTAX,
            0xB5,
            &data,
        );
        assert!(hdr_metadata.has_agtm());
    }

    #[test]
    fn wrong_type() {
        let data = [0x00, 0x90, 0x00, 0xff, 0x00, 0x80, 0x07, 0xd0];
        let mut hdr_metadata = HdrMetadata::default();
        set_agtm_from_t35_with_country_code(
            &mut hdr_metadata,
            &RejectingParser,
            OLD_SYNTAX,
            0xB5,
            &data,
        );
        assert!(!hdr_metadata.has_agtm());
    }

    #[test]
    fn data_too_short() {
        let data = [0x58, 0x90, 0x69];
        let mut hdr_metadata = HdrMetadata::default();
        set_agtm_from_t35_with_country_code(
            &mut hdr_metadata,
            &RejectingParser,
            OLD_SYNTAX,
            0xB5,
            &data,
        );
        assert!(!hdr_metadata.has_agtm());
    }

    #[test]
    fn wrong_country_code() {
        let data = [0x00, 0x90, 0x00, 0x01, 0x00, 0x80, 0x07, 0xd0];
        let mut hdr_metadata = HdrMetadata::default();
        set_agtm_from_t35_with_country_code(
            &mut hdr_metadata,
            &RejectingParser,
            OLD_SYNTAX,
            0x00,
            &data,
        );
        assert!(!hdr_metadata.has_agtm());
    }
}
