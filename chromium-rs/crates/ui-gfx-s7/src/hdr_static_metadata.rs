// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! HDR static capabilities of a display, `gfx::HDRStaticMetadata`
//! (`ui/gfx/hdr_static_metadata.h` and `.cc`).

/// Electro-optical transfer functions, as in CEA 861.G-2018 Table 43.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Eotf {
    /// "Traditional Gamma - SDR Luminance Range".
    GammaSdrRange = 0,
    /// "Traditional Gamma - HDR Luminance Range".
    GammaHdrRange = 1,
    /// SMPTE ST 2084 (PQ).
    Pq = 2,
    /// Hybrid Log-Gamma.
    Hlg = 3,
}

/// Static metadata of an HDR display. A value of 0.0 in any of the fields
/// means that it is not indicated. The default value has all fields zero.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HDRStaticMetadata {
    /// Desired content max luminance, in cd/m2.
    pub max: f64,
    /// Desired content max frame-average luminance, in cd/m2.
    pub max_avg: f64,
    /// Desired content min luminance, in cd/m2.
    pub min: f64,
    /// Bit mask of supported EOTFs, as built by [`HDRStaticMetadata::eotf_mask`].
    pub supported_eotf_mask: u8,
}

impl HDRStaticMetadata {
    /// Creates metadata with the given fields.
    pub fn new(max: f64, max_avg: f64, min: f64, supported_eotf_mask: u8) -> Self {
        Self {
            max,
            max_avg,
            min,
            supported_eotf_mask,
        }
    }

    /// Returns true if `eotf` is in the supported mask.
    pub fn is_eotf_supported(&self, eotf: Eotf) -> bool {
        (self.supported_eotf_mask & Self::eotf_mask(&[eotf])) != 0
    }

    /// Returns the bit mask with one bit for each of `eotfs`.
    pub fn eotf_mask(eotfs: &[Eotf]) -> u8 {
        eotfs
            .iter()
            .fold(0u8, |mask, &eotf| mask | (1u8 << (eotf as u8)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_all_zero() {
        let metadata = HDRStaticMetadata::default();
        assert_eq!(metadata.max, 0.0);
        assert_eq!(metadata.max_avg, 0.0);
        assert_eq!(metadata.min, 0.0);
        assert_eq!(metadata.supported_eotf_mask, 0);
    }

    #[test]
    fn eotf_mask_sets_one_bit_per_eotf() {
        assert_eq!(HDRStaticMetadata::eotf_mask(&[]), 0);
        assert_eq!(HDRStaticMetadata::eotf_mask(&[Eotf::GammaSdrRange]), 1);
        assert_eq!(HDRStaticMetadata::eotf_mask(&[Eotf::Pq]), 4);
        assert_eq!(
            HDRStaticMetadata::eotf_mask(&[Eotf::GammaHdrRange, Eotf::Hlg]),
            0b1010
        );
        assert_eq!(
            HDRStaticMetadata::eotf_mask(&[
                Eotf::GammaSdrRange,
                Eotf::GammaHdrRange,
                Eotf::Pq,
                Eotf::Hlg
            ]),
            0b1111
        );
    }

    #[test]
    fn is_eotf_supported_reads_the_mask() {
        let metadata = HDRStaticMetadata::new(
            1000.0,
            400.0,
            0.5,
            HDRStaticMetadata::eotf_mask(&[Eotf::Pq, Eotf::Hlg]),
        );
        assert!(metadata.is_eotf_supported(Eotf::Pq));
        assert!(metadata.is_eotf_supported(Eotf::Hlg));
        assert!(!metadata.is_eotf_supported(Eotf::GammaSdrRange));
        assert!(!metadata.is_eotf_supported(Eotf::GammaHdrRange));
        assert_eq!(metadata, metadata.clone());
        assert_eq!(metadata.max, 1000.0);
        assert_eq!(metadata.max_avg, 400.0);
        assert_eq!(metadata.min, 0.5);
    }
}
