// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `ui/gfx/hdr_metadata.h` and `.cc`, in part.
//!
//! The Skia HDR types (`skhdr::MasteringDisplayColorVolume`,
//! `skhdr::ContentLightLevelInformation` and `skhdr::AdaptiveGlobalToneMap`)
//! are not ported. The types of the same shape in `chromium-mojom`, which are
//! the serialized form of those Skia types, stand in for them here. The
//! comparisons follow the C++ member order and `std::weak_order`.
//!
//! Not ported, because they need the Skia classes, which are not in any crate:
//! the constructor from a `skhdr::Metadata`, and `SetSerializedAgtm` (the
//! `skhdr` parser). `SetExtendedRangeWithHeadroom` needs the default HDR
//! reference white of Skia, for an AGTM item that is not there yet.
//! `GetWaylandReferenceLuminance` needs the Skia color space transfer function,
//! and `ToString` the `toString` of the Skia types.

use std::cmp::Ordering;

use chromium_mojom::skia::public::mojom::hdr_metadata::{
    SkHdrAdaptiveGlobalToneMap, SkHdrAgtmAlternateImage, SkHdrAgtmColorGainFunction,
    SkHdrAgtmComponentMixingFunction, SkHdrAgtmGainCurve, SkHdrAgtmGainCurveControlPoint,
    SkHdrAgtmHeadroomAdaptiveToneMap, SkHdrContentLightLevelInformation,
    SkHdrMasteringDisplayColorVolume,
};
use chromium_mojom::skia::public::mojom::skcolorspace_primaries::SkColorSpacePrimaries;
use dbus_s1::skcolorspace_primaries::{named, ColorSpacePrimaries};

/// HDR metadata common for HDR10 and WebM/VP9-based HDR formats.
#[derive(Clone, Debug, Default)]
pub struct HdrMetadata {
    mdcv: Option<SkHdrMasteringDisplayColorVolume>,
    clli: Option<SkHdrContentLightLevelInformation>,
    agtm: Option<SkHdrAdaptiveGlobalToneMap>,
}

/// For HDR content that does not specify a headroom, this value is the (linear)
/// headroom of HLG and most PQ content.
pub const DEFAULT_HDR_HEADROOM: f32 = 1000.0 / 203.0;

/// HDR metadata types as described in
/// <https://w3c.github.io/media-capabilities/#enumdef-hdrmetadatatype>.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum HdrMetadataType {
    #[default]
    None = 0,
    SmpteSt2086 = 1,
    SmpteSt2094_10 = 2,
    SmpteSt2094_40 = 3,
}

/// The default SMPTE ST 2086 metadata, `kDefaults2086` in C++: the Rec2020
/// gamut, a maximum luminance of 1,000 nits and a minimum of 0 nits.
fn default_mdcv() -> SkHdrMasteringDisplayColorVolume {
    SkHdrMasteringDisplayColorVolume {
        primaries: to_mojom_primaries(named::REC2020),
        max_luminance: 1000.0,
        min_luminance: 0.0,
    }
}

/// Converts the Skia primaries of `dbus-s1` to the mojom type of the same shape.
fn to_mojom_primaries(primaries: ColorSpacePrimaries) -> SkColorSpacePrimaries {
    SkColorSpacePrimaries {
        rX: primaries.r_x,
        rY: primaries.r_y,
        gX: primaries.g_x,
        gY: primaries.g_y,
        bX: primaries.b_x,
        bY: primaries.b_y,
        wX: primaries.w_x,
        wY: primaries.w_y,
    }
}

/// Whether the primaries are `SkNamedPrimariesExt::kInvalid`, which has all
/// eight values zero.
fn is_invalid_primaries(primaries: &SkColorSpacePrimaries) -> bool {
    [
        primaries.rX,
        primaries.rY,
        primaries.gX,
        primaries.gY,
        primaries.bX,
        primaries.bY,
        primaries.wX,
        primaries.wY,
    ]
    .iter()
    .all(|&value| value == 0.0)
}

/// `std::weak_order` for `float`: -0 and +0 are equivalent, and NaN is greater
/// than every other value, and equal to another NaN.
fn weak_order_f32(a: f32, b: f32) -> Ordering {
    match (a.is_nan(), b.is_nan()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => a.partial_cmp(&b).unwrap_or(Ordering::Equal),
    }
}

/// `Compare` of two optional values: an absent value is less than a present one.
fn compare_optional<T>(
    a: &Option<T>,
    b: &Option<T>,
    compare: impl Fn(&T, &T) -> Ordering,
) -> Ordering {
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some(x), Some(y)) => compare(x, y),
    }
}

/// `Compare` of two vectors: the length first, then the elements in order.
fn compare_vec<T>(a: &[T], b: &[T], compare: impl Fn(&T, &T) -> Ordering) -> Ordering {
    a.len().cmp(&b.len()).then_with(|| {
        a.iter()
            .zip(b.iter())
            .map(|(x, y)| compare(x, y))
            .find(|ordering| *ordering != Ordering::Equal)
            .unwrap_or(Ordering::Equal)
    })
}

/// Compares the fields of two values in order, as the C++ `COMPARE_MEMBER`
/// macros do.
macro_rules! compare_fields {
    ($a:expr, $b:expr; $($compare:expr),+ $(,)?) => {{
        let mut ordering = Ordering::Equal;
        $(
            if ordering == Ordering::Equal {
                ordering = $compare($a, $b);
            }
        )+
        ordering
    }};
}

fn compare_primaries(a: &SkColorSpacePrimaries, b: &SkColorSpacePrimaries) -> Ordering {
    compare_fields!(a, b;
        |a: &SkColorSpacePrimaries, b: &SkColorSpacePrimaries| weak_order_f32(a.rX, b.rX),
        |a: &SkColorSpacePrimaries, b: &SkColorSpacePrimaries| weak_order_f32(a.rY, b.rY),
        |a: &SkColorSpacePrimaries, b: &SkColorSpacePrimaries| weak_order_f32(a.gX, b.gX),
        |a: &SkColorSpacePrimaries, b: &SkColorSpacePrimaries| weak_order_f32(a.gY, b.gY),
        |a: &SkColorSpacePrimaries, b: &SkColorSpacePrimaries| weak_order_f32(a.bX, b.bX),
        |a: &SkColorSpacePrimaries, b: &SkColorSpacePrimaries| weak_order_f32(a.bY, b.bY),
        |a: &SkColorSpacePrimaries, b: &SkColorSpacePrimaries| weak_order_f32(a.wX, b.wX),
        |a: &SkColorSpacePrimaries, b: &SkColorSpacePrimaries| weak_order_f32(a.wY, b.wY),
    )
}

fn compare_clli(
    a: &SkHdrContentLightLevelInformation,
    b: &SkHdrContentLightLevelInformation,
) -> Ordering {
    weak_order_f32(a.max_cll, b.max_cll).then(weak_order_f32(a.max_fall, b.max_fall))
}

fn compare_mdcv(
    a: &SkHdrMasteringDisplayColorVolume,
    b: &SkHdrMasteringDisplayColorVolume,
) -> Ordering {
    compare_primaries(&a.primaries, &b.primaries)
        .then(weak_order_f32(a.max_luminance, b.max_luminance))
        .then(weak_order_f32(a.min_luminance, b.min_luminance))
}

fn compare_control_point(
    a: &SkHdrAgtmGainCurveControlPoint,
    b: &SkHdrAgtmGainCurveControlPoint,
) -> Ordering {
    weak_order_f32(a.x, b.x)
        .then(weak_order_f32(a.y, b.y))
        .then(weak_order_f32(a.m, b.m))
}

fn compare_gain_curve(a: &SkHdrAgtmGainCurve, b: &SkHdrAgtmGainCurve) -> Ordering {
    compare_vec(&a.control_points, &b.control_points, compare_control_point)
}

fn compare_mixing(
    a: &SkHdrAgtmComponentMixingFunction,
    b: &SkHdrAgtmComponentMixingFunction,
) -> Ordering {
    weak_order_f32(a.red, b.red)
        .then(weak_order_f32(a.green, b.green))
        .then(weak_order_f32(a.blue, b.blue))
        .then(weak_order_f32(a.max, b.max))
        .then(weak_order_f32(a.min, b.min))
        .then(weak_order_f32(a.component, b.component))
}

fn compare_color_gain(a: &SkHdrAgtmColorGainFunction, b: &SkHdrAgtmColorGainFunction) -> Ordering {
    compare_mixing(&a.component_mixing, &b.component_mixing)
        .then_with(|| compare_gain_curve(&a.gain_curve, &b.gain_curve))
}

fn compare_alternate_image(a: &SkHdrAgtmAlternateImage, b: &SkHdrAgtmAlternateImage) -> Ordering {
    weak_order_f32(a.hdr_headroom, b.hdr_headroom)
        .then_with(|| compare_color_gain(&a.color_gain_function, &b.color_gain_function))
}

fn compare_headroom_map(
    a: &SkHdrAgtmHeadroomAdaptiveToneMap,
    b: &SkHdrAgtmHeadroomAdaptiveToneMap,
) -> Ordering {
    weak_order_f32(a.baseline_hdr_headroom, b.baseline_hdr_headroom)
        .then_with(|| {
            compare_primaries(
                &a.gain_application_space_primaries,
                &b.gain_application_space_primaries,
            )
        })
        .then_with(|| {
            compare_vec(
                &a.alternate_images,
                &b.alternate_images,
                compare_alternate_image,
            )
        })
}

fn compare_agtm(a: &SkHdrAdaptiveGlobalToneMap, b: &SkHdrAdaptiveGlobalToneMap) -> Ordering {
    weak_order_f32(a.hdr_reference_white, b.hdr_reference_white).then_with(|| {
        compare_optional(
            &a.headroom_adaptive_tone_map,
            &b.headroom_adaptive_tone_map,
            compare_headroom_map,
        )
    })
}

impl HdrMetadata {
    /// The metadata with the MDCV and CLLI items, as the C++ two-item constructor.
    pub fn from_mdcv_and_clli(
        mdcv: SkHdrMasteringDisplayColorVolume,
        clli: SkHdrContentLightLevelInformation,
    ) -> Self {
        Self {
            mdcv: Some(mdcv),
            clli: Some(clli),
            agtm: None,
        }
    }

    /// The metadata with only the MDCV item.
    pub fn from_mdcv(mdcv: SkHdrMasteringDisplayColorVolume) -> Self {
        Self {
            mdcv: Some(mdcv),
            clli: None,
            agtm: None,
        }
    }

    /// The metadata with only the CLLI item.
    pub fn from_clli(clli: SkHdrContentLightLevelInformation) -> Self {
        Self {
            mdcv: None,
            clli: Some(clli),
            agtm: None,
        }
    }

    /// Sets the adaptive global tone mapping (AGTM) metadata.
    pub fn set_agtm(&mut self, agtm: SkHdrAdaptiveGlobalToneMap) {
        self.agtm = Some(agtm);
    }

    /// Whether there is AGTM metadata.
    pub fn has_agtm(&self) -> bool {
        self.agtm.is_some()
    }

    /// The AGTM metadata, if there is any. The C++ code CHECKs that it exists.
    pub fn get_agtm(&self) -> Option<&SkHdrAdaptiveGlobalToneMap> {
        self.agtm.as_ref()
    }

    /// Sets the HDR reference white, the number of nits of SDR white, in the
    /// AGTM metadata. The AGTM metadata is created with its defaults if absent.
    pub fn set_hdr_reference_white(&mut self, nits: f32) {
        let agtm = self
            .agtm
            .get_or_insert_with(SkHdrAdaptiveGlobalToneMap::default);
        agtm.hdr_reference_white = nits;
    }

    /// Sets the mastering display color volume (MDCV) metadata.
    pub fn set_mdcv(&mut self, smpte: SkHdrMasteringDisplayColorVolume) {
        self.mdcv = Some(smpte);
    }

    /// Whether there is MDCV metadata.
    pub fn has_mdcv(&self) -> bool {
        self.mdcv.is_some()
    }

    /// The MDCV metadata, if there is any. The C++ code CHECKs that it exists.
    pub fn get_mdcv(&self) -> Option<&SkHdrMasteringDisplayColorVolume> {
        self.mdcv.as_ref()
    }

    /// Sets the content light level information (CLLI) metadata.
    pub fn set_clli(&mut self, cta: SkHdrContentLightLevelInformation) {
        self.clli = Some(cta);
    }

    /// Whether there is CLLI metadata.
    pub fn has_clli(&self) -> bool {
        self.clli.is_some()
    }

    /// The CLLI metadata, if there is any. The C++ code CHECKs that it exists.
    pub fn get_clli(&self) -> Option<&SkHdrContentLightLevelInformation> {
        self.clli.as_ref()
    }

    /// Resets all metadata to be unspecified.
    pub fn reset(&mut self) {
        self.mdcv = None;
        self.clli = None;
        self.agtm = None;
    }

    /// For each metadata item of `other` that is specified, replaces the item of
    /// `self` with it.
    pub fn merge_metadata_from(&mut self, other: &HdrMetadata) {
        if let Some(mdcv) = &other.mdcv {
            self.mdcv = Some(mdcv.clone());
        }
        if let Some(clli) = &other.clli {
            self.clli = Some(clli.clone());
        }
        if let Some(agtm) = &other.agtm {
            self.agtm = Some(agtm.clone());
        }
    }

    /// Whether `self` holds no metadata.
    pub fn is_empty(&self) -> bool {
        self.mdcv.is_none() && self.clli.is_none() && self.agtm.is_none()
    }

    /// The maximum luminance of the metadata, in nits: the CTA 861.3 maximum
    /// content light level if present, else the SMPTE ST 2086 maximum
    /// luminance, else 1,000 nits.
    pub fn get_content_max_luminance(metadata: &HdrMetadata) -> f32 {
        if let Some(clli) = &metadata.clli {
            if clli.max_cll > 0.0 {
                return clli.max_cll;
            }
        }
        if let Some(mdcv) = &metadata.mdcv {
            if mdcv.max_luminance > 0.0 {
                return mdcv.max_luminance;
            }
        }
        1000.0
    }

    /// `PopulateUnspecifiedWithDefaults`: a copy of `hdr_metadata` whose MDCV item
    /// is fully populated. Without any metadata, the result is the default MDCV.
    /// An unspecified gamut becomes Rec2020, and an unspecified maximum luminance
    /// becomes 1,000 nits. The CLLI and AGTM items are kept.
    pub fn populate_unspecified_with_defaults(hdr_metadata: &HdrMetadata) -> HdrMetadata {
        if hdr_metadata.is_empty() {
            return Self::from_mdcv(default_mdcv());
        }
        let mut result = hdr_metadata.clone();
        if result.mdcv.is_none() {
            result.mdcv = Some(default_mdcv());
            return result;
        }
        if let Some(mdcv) = result.mdcv.as_mut() {
            if is_invalid_primaries(&mdcv.primaries) {
                mdcv.primaries = to_mojom_primaries(named::REC2020);
            }
            if mdcv.max_luminance == 0.0 {
                mdcv.max_luminance = default_mdcv().max_luminance;
            }
        }
        result
    }
}

/// `operator==`: equal when the comparison of the three items, in the C++ member
/// order, is equivalent. So two NaN values compare equal, as in C++.
impl PartialEq for HdrMetadata {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for HdrMetadata {}

impl PartialOrd for HdrMetadata {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// `operator<=>`: the C++ comparison of the three items, in the C++ member order.
impl Ord for HdrMetadata {
    fn cmp(&self, other: &Self) -> Ordering {
        compare_optional(&self.clli, &other.clli, compare_clli)
            .then_with(|| compare_optional(&self.mdcv, &other.mdcv, compare_mdcv))
            .then_with(|| compare_optional(&self.agtm, &other.agtm, compare_agtm))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_metadata_has_no_items() {
        let metadata = HdrMetadata::default();
        assert!(metadata.is_empty());
        assert!(!metadata.has_agtm() && !metadata.has_mdcv() && !metadata.has_clli());
    }

    #[test]
    fn hdr_reference_white_creates_agtm() {
        let mut metadata = HdrMetadata::default();
        metadata.set_hdr_reference_white(203.0);
        assert!(metadata.has_agtm());
        assert_eq!(
            metadata.get_agtm().map(|a| a.hdr_reference_white),
            Some(203.0)
        );
    }

    #[test]
    fn content_max_luminance_prefers_clli_then_mdcv() {
        let mut metadata = HdrMetadata::default();
        assert_eq!(HdrMetadata::get_content_max_luminance(&metadata), 1000.0);
        metadata.set_mdcv(SkHdrMasteringDisplayColorVolume {
            max_luminance: 600.0,
            ..Default::default()
        });
        assert_eq!(HdrMetadata::get_content_max_luminance(&metadata), 600.0);
        metadata.set_clli(SkHdrContentLightLevelInformation {
            max_cll: 400.0,
            max_fall: 100.0,
        });
        assert_eq!(HdrMetadata::get_content_max_luminance(&metadata), 400.0);
    }

    #[test]
    fn merge_replaces_only_specified_items() {
        let mut metadata = HdrMetadata::default();
        metadata.set_hdr_reference_white(100.0);
        let mut other = HdrMetadata::default();
        other.set_clli(SkHdrContentLightLevelInformation {
            max_cll: 1.0,
            max_fall: 0.5,
        });
        metadata.merge_metadata_from(&other);
        assert!(metadata.has_agtm());
        assert!(metadata.has_clli());
        metadata.reset();
        assert!(metadata.is_empty());
    }

    #[test]
    fn ordering_puts_absent_items_first() {
        let empty = HdrMetadata::default();
        let mut with_clli = HdrMetadata::default();
        with_clli.set_clli(SkHdrContentLightLevelInformation::default());
        assert_eq!(empty.cmp(&with_clli), Ordering::Less);
        assert_eq!(with_clli.cmp(&with_clli.clone()), Ordering::Equal);
    }

    #[test]
    fn negative_zero_is_equivalent_to_zero() {
        assert_eq!(weak_order_f32(-0.0, 0.0), Ordering::Equal);
        assert_eq!(weak_order_f32(f32::NAN, 1.0), Ordering::Greater);
    }

    #[test]
    fn populate_empty_metadata_gives_the_default_mdcv() {
        let populated = HdrMetadata::populate_unspecified_with_defaults(&HdrMetadata::default());
        assert_eq!(populated.mdcv, Some(default_mdcv()));
        assert!(!populated.has_clli() && !populated.has_agtm());
        assert_eq!(populated.mdcv.map(|m| m.max_luminance), Some(1000.0));
    }

    #[test]
    fn populate_fills_unspecified_gamut_and_max_luminance() {
        let mut metadata = HdrMetadata::default();
        metadata.set_mdcv(SkHdrMasteringDisplayColorVolume {
            primaries: SkColorSpacePrimaries::default(),
            max_luminance: 0.0,
            min_luminance: 0.5,
        });
        let populated = HdrMetadata::populate_unspecified_with_defaults(&metadata);
        let mdcv = populated.mdcv.clone().unwrap_or_default();
        assert_eq!(mdcv.primaries, to_mojom_primaries(named::REC2020));
        assert_eq!(mdcv.max_luminance, 1000.0);
        // The minimum luminance is kept, as the C++ code only fills in two items.
        assert_eq!(mdcv.min_luminance, 0.5);
    }

    #[test]
    fn populate_keeps_specified_mdcv_and_clli() {
        let mut metadata = HdrMetadata::default();
        metadata.set_mdcv(SkHdrMasteringDisplayColorVolume {
            primaries: to_mojom_primaries(named::P3),
            max_luminance: 600.0,
            min_luminance: 0.0,
        });
        metadata.set_clli(SkHdrContentLightLevelInformation {
            max_cll: 400.0,
            max_fall: 100.0,
        });
        let populated = HdrMetadata::populate_unspecified_with_defaults(&metadata);
        let mdcv = populated.mdcv.clone().unwrap_or_default();
        assert_eq!(mdcv.primaries, to_mojom_primaries(named::P3));
        assert_eq!(mdcv.max_luminance, 600.0);
        assert_eq!(populated.get_clli().map(|c| c.max_cll), Some(400.0));
    }

    #[test]
    fn populate_adds_default_mdcv_to_clli_only_metadata() {
        let mut metadata = HdrMetadata::default();
        metadata.set_clli(SkHdrContentLightLevelInformation {
            max_cll: 400.0,
            max_fall: 100.0,
        });
        let populated = HdrMetadata::populate_unspecified_with_defaults(&metadata);
        assert_eq!(populated.mdcv, Some(default_mdcv()));
        assert_eq!(populated.get_clli().map(|c| c.max_fall), Some(100.0));
        assert!(!populated.has_agtm());
    }
}
