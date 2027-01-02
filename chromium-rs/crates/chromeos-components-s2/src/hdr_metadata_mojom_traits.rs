// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `skia/public/mojom/hdr_metadata_mojom_traits.h`.
//!
//! The C++ maps the `skia::mojom::SkHdr*` structs to the `skhdr::` types of
//! Skia. Those types are not in the source tree, so this module defines them
//! with the same fields (the `f` prefix is dropped). Reading a mojom struct
//! gives `None` where the C++ `Read` returns false: a non-finite float, or a
//! nested struct that does not read. The per-field getters of the C++ traits
//! are the fields of these structs, and the `From` impls are the `ToMojom`
//! direction.
//!
//! `skhdr::AdaptiveGlobalToneMap::isValid()` is a Skia method that is not in
//! the source tree. Its rule is given by the caller, as `is_valid`.

use chromium_mojom::skia::public::mojom::hdr_metadata as mojom;
use chromium_mojom::skia::public::mojom::skcolorspace_primaries::SkColorSpacePrimaries;

/// `skhdr::ContentLightLevelInformation`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ContentLightLevelInformation {
    pub max_cll: f32,
    pub max_fall: f32,
}

/// `skhdr::MasteringDisplayColorVolume`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct MasteringDisplayColorVolume {
    pub display_primaries: SkColorSpacePrimaries,
    pub maximum_display_mastering_luminance: f32,
    pub minimum_display_mastering_luminance: f32,
}

/// `skhdr::AdaptiveGlobalToneMap::GainCurve::ControlPoint`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct GainCurveControlPoint {
    pub x: f32,
    pub y: f32,
    pub m: f32,
}

/// `skhdr::AdaptiveGlobalToneMap::GainCurve`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct GainCurve {
    pub control_points: Vec<GainCurveControlPoint>,
}

/// `skhdr::AdaptiveGlobalToneMap::ComponentMixingFunction`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ComponentMixingFunction {
    pub red: f32,
    pub green: f32,
    pub blue: f32,
    pub max: f32,
    pub min: f32,
    pub component: f32,
}

/// `skhdr::AdaptiveGlobalToneMap::ColorGainFunction`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ColorGainFunction {
    pub component_mixing: ComponentMixingFunction,
    pub gain_curve: GainCurve,
}

/// `skhdr::AdaptiveGlobalToneMap::AlternateImage`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct AlternateImage {
    pub hdr_headroom: f32,
    pub color_gain_function: ColorGainFunction,
}

/// `skhdr::AdaptiveGlobalToneMap::HeadroomAdaptiveToneMap`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct HeadroomAdaptiveToneMap {
    pub baseline_hdr_headroom: f32,
    pub gain_application_space_primaries: SkColorSpacePrimaries,
    pub alternate_images: Vec<AlternateImage>,
}

/// `skhdr::AdaptiveGlobalToneMap`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct AdaptiveGlobalToneMap {
    pub hdr_reference_white: f32,
    pub headroom_adaptive_tone_map: Option<HeadroomAdaptiveToneMap>,
}

/// `StructTraits<SkHdrContentLightLevelInformationDataView, ...>::Read`.
pub fn read_content_light_level_information(
    data: &mojom::SkHdrContentLightLevelInformation,
) -> Option<ContentLightLevelInformation> {
    if !data.max_cll.is_finite() || !data.max_fall.is_finite() {
        return None;
    }
    Some(ContentLightLevelInformation {
        max_cll: data.max_cll,
        max_fall: data.max_fall,
    })
}

/// `StructTraits<SkColorSpacePrimariesDataView, ::SkColorSpacePrimaries>::Read`
/// of `skcolorspace_primaries_mojom_traits.h`: all eight values must be
/// finite.
pub fn read_color_space_primaries(data: &SkColorSpacePrimaries) -> Option<SkColorSpacePrimaries> {
    let values = [
        data.rX, data.rY, data.gX, data.gY, data.bX, data.bY, data.wX, data.wY,
    ];
    if values.iter().any(|value| !value.is_finite()) {
        return None;
    }
    Some(data.clone())
}

/// `StructTraits<SkHdrMasteringDisplayColorVolumeDataView, ...>::Read`.
pub fn read_mastering_display_color_volume(
    data: &mojom::SkHdrMasteringDisplayColorVolume,
) -> Option<MasteringDisplayColorVolume> {
    if !data.max_luminance.is_finite() || !data.min_luminance.is_finite() {
        return None;
    }
    Some(MasteringDisplayColorVolume {
        display_primaries: read_color_space_primaries(&data.primaries)?,
        maximum_display_mastering_luminance: data.max_luminance,
        minimum_display_mastering_luminance: data.min_luminance,
    })
}

/// `StructTraits<SkHdrAgtmGainCurveControlPointDataView, ...>::Read`.
pub fn read_gain_curve_control_point(
    data: &mojom::SkHdrAgtmGainCurveControlPoint,
) -> Option<GainCurveControlPoint> {
    if !data.x.is_finite() || !data.y.is_finite() || !data.m.is_finite() {
        return None;
    }
    Some(GainCurveControlPoint {
        x: data.x,
        y: data.y,
        m: data.m,
    })
}

/// `StructTraits<SkHdrAgtmGainCurveDataView, ...>::Read`.
pub fn read_gain_curve(data: &mojom::SkHdrAgtmGainCurve) -> Option<GainCurve> {
    let control_points = data
        .control_points
        .iter()
        .map(read_gain_curve_control_point)
        .collect::<Option<Vec<_>>>()?;
    Some(GainCurve { control_points })
}

/// `StructTraits<SkHdrAgtmComponentMixingFunctionDataView, ...>::Read`.
pub fn read_component_mixing_function(
    data: &mojom::SkHdrAgtmComponentMixingFunction,
) -> Option<ComponentMixingFunction> {
    let values = [
        data.red,
        data.green,
        data.blue,
        data.max,
        data.min,
        data.component,
    ];
    if values.iter().any(|value| !value.is_finite()) {
        return None;
    }
    Some(ComponentMixingFunction {
        red: data.red,
        green: data.green,
        blue: data.blue,
        max: data.max,
        min: data.min,
        component: data.component,
    })
}

/// `StructTraits<SkHdrAgtmColorGainFunctionDataView, ...>::Read`.
pub fn read_color_gain_function(
    data: &mojom::SkHdrAgtmColorGainFunction,
) -> Option<ColorGainFunction> {
    Some(ColorGainFunction {
        component_mixing: read_component_mixing_function(&data.component_mixing)?,
        gain_curve: read_gain_curve(&data.gain_curve)?,
    })
}

/// `StructTraits<SkHdrAgtmAlternateImageDataView, ...>::Read`.
pub fn read_alternate_image(data: &mojom::SkHdrAgtmAlternateImage) -> Option<AlternateImage> {
    if !data.hdr_headroom.is_finite() {
        return None;
    }
    Some(AlternateImage {
        hdr_headroom: data.hdr_headroom,
        color_gain_function: read_color_gain_function(&data.color_gain_function)?,
    })
}

/// `StructTraits<SkHdrAgtmHeadroomAdaptiveToneMapDataView, ...>::Read`.
pub fn read_headroom_adaptive_tone_map(
    data: &mojom::SkHdrAgtmHeadroomAdaptiveToneMap,
) -> Option<HeadroomAdaptiveToneMap> {
    if !data.baseline_hdr_headroom.is_finite() {
        return None;
    }
    let alternate_images = data
        .alternate_images
        .iter()
        .map(read_alternate_image)
        .collect::<Option<Vec<_>>>()?;
    Some(HeadroomAdaptiveToneMap {
        baseline_hdr_headroom: data.baseline_hdr_headroom,
        gain_application_space_primaries: read_color_space_primaries(
            &data.gain_application_space_primaries,
        )?,
        alternate_images,
    })
}

/// `StructTraits<SkHdrAdaptiveGlobalToneMapDataView, ...>::Read`. `is_valid`
/// is the C++ `isValid()` of the result, which is supplied by the caller.
pub fn read_adaptive_global_tone_map(
    data: &mojom::SkHdrAdaptiveGlobalToneMap,
    is_valid: impl FnOnce(&AdaptiveGlobalToneMap) -> bool,
) -> Option<AdaptiveGlobalToneMap> {
    if !data.hdr_reference_white.is_finite() {
        return None;
    }
    let headroom_adaptive_tone_map = match &data.headroom_adaptive_tone_map {
        Some(map) => Some(read_headroom_adaptive_tone_map(map)?),
        None => None,
    };
    let tone_map = AdaptiveGlobalToneMap {
        hdr_reference_white: data.hdr_reference_white,
        headroom_adaptive_tone_map,
    };
    is_valid(&tone_map).then_some(tone_map)
}

impl From<&ContentLightLevelInformation> for mojom::SkHdrContentLightLevelInformation {
    fn from(info: &ContentLightLevelInformation) -> Self {
        Self {
            max_cll: info.max_cll,
            max_fall: info.max_fall,
        }
    }
}

impl From<&MasteringDisplayColorVolume> for mojom::SkHdrMasteringDisplayColorVolume {
    fn from(volume: &MasteringDisplayColorVolume) -> Self {
        Self {
            primaries: volume.display_primaries.clone(),
            max_luminance: volume.maximum_display_mastering_luminance,
            min_luminance: volume.minimum_display_mastering_luminance,
        }
    }
}

impl From<&GainCurveControlPoint> for mojom::SkHdrAgtmGainCurveControlPoint {
    fn from(point: &GainCurveControlPoint) -> Self {
        Self {
            x: point.x,
            y: point.y,
            m: point.m,
        }
    }
}

impl From<&GainCurve> for mojom::SkHdrAgtmGainCurve {
    fn from(curve: &GainCurve) -> Self {
        Self {
            control_points: curve.control_points.iter().map(Into::into).collect(),
        }
    }
}

impl From<&ComponentMixingFunction> for mojom::SkHdrAgtmComponentMixingFunction {
    fn from(function: &ComponentMixingFunction) -> Self {
        Self {
            red: function.red,
            green: function.green,
            blue: function.blue,
            max: function.max,
            min: function.min,
            component: function.component,
        }
    }
}

impl From<&ColorGainFunction> for mojom::SkHdrAgtmColorGainFunction {
    fn from(function: &ColorGainFunction) -> Self {
        Self {
            component_mixing: (&function.component_mixing).into(),
            gain_curve: (&function.gain_curve).into(),
        }
    }
}

impl From<&AlternateImage> for mojom::SkHdrAgtmAlternateImage {
    fn from(image: &AlternateImage) -> Self {
        Self {
            hdr_headroom: image.hdr_headroom,
            color_gain_function: (&image.color_gain_function).into(),
        }
    }
}

impl From<&HeadroomAdaptiveToneMap> for mojom::SkHdrAgtmHeadroomAdaptiveToneMap {
    fn from(map: &HeadroomAdaptiveToneMap) -> Self {
        Self {
            baseline_hdr_headroom: map.baseline_hdr_headroom,
            gain_application_space_primaries: map.gain_application_space_primaries.clone(),
            alternate_images: map.alternate_images.iter().map(Into::into).collect(),
        }
    }
}

impl From<&AdaptiveGlobalToneMap> for mojom::SkHdrAdaptiveGlobalToneMap {
    fn from(map: &AdaptiveGlobalToneMap) -> Self {
        Self {
            hdr_reference_white: map.hdr_reference_white,
            headroom_adaptive_tone_map: map.headroom_adaptive_tone_map.as_ref().map(Into::into),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn primaries() -> SkColorSpacePrimaries {
        SkColorSpacePrimaries {
            rX: 0.64,
            rY: 0.33,
            gX: 0.3,
            gY: 0.6,
            bX: 0.15,
            bY: 0.06,
            wX: 0.3127,
            wY: 0.329,
        }
    }

    fn tone_map_mojom() -> mojom::SkHdrAdaptiveGlobalToneMap {
        mojom::SkHdrAdaptiveGlobalToneMap {
            hdr_reference_white: 203.0,
            headroom_adaptive_tone_map: Some(mojom::SkHdrAgtmHeadroomAdaptiveToneMap {
                baseline_hdr_headroom: 1.0,
                gain_application_space_primaries: primaries(),
                alternate_images: vec![mojom::SkHdrAgtmAlternateImage {
                    hdr_headroom: 2.0,
                    color_gain_function: mojom::SkHdrAgtmColorGainFunction {
                        component_mixing: mojom::SkHdrAgtmComponentMixingFunction {
                            red: 0.1,
                            green: 0.2,
                            blue: 0.3,
                            max: 0.4,
                            min: 0.5,
                            component: 0.6,
                        },
                        gain_curve: mojom::SkHdrAgtmGainCurve {
                            control_points: vec![mojom::SkHdrAgtmGainCurveControlPoint {
                                x: 0.0,
                                y: 0.0,
                                m: 1.0,
                            }],
                        },
                    },
                }],
            }),
        }
    }

    #[test]
    fn content_light_level_round_trips() {
        let mojom_info = mojom::SkHdrContentLightLevelInformation {
            max_cll: 1000.0,
            max_fall: 400.0,
        };
        let info = read_content_light_level_information(&mojom_info);
        assert_eq!(
            info,
            Some(ContentLightLevelInformation {
                max_cll: 1000.0,
                max_fall: 400.0,
            })
        );
        let back = info.map(|info| mojom::SkHdrContentLightLevelInformation::from(&info));
        assert_eq!(back, Some(mojom_info));
    }

    #[test]
    fn non_finite_values_are_rejected() {
        let bad = mojom::SkHdrContentLightLevelInformation {
            max_cll: f32::NAN,
            max_fall: 1.0,
        };
        assert_eq!(read_content_light_level_information(&bad), None);
        let infinite = mojom::SkHdrMasteringDisplayColorVolume {
            primaries: primaries(),
            max_luminance: f32::INFINITY,
            min_luminance: 0.0,
        };
        assert_eq!(read_mastering_display_color_volume(&infinite), None);
        let mixing = mojom::SkHdrAgtmComponentMixingFunction {
            red: 0.0,
            green: 0.0,
            blue: 0.0,
            max: 0.0,
            min: f32::NEG_INFINITY,
            component: 0.0,
        };
        assert_eq!(read_component_mixing_function(&mixing), None);
    }

    #[test]
    fn non_finite_primaries_are_rejected_like_the_cpp_read() {
        // ReadPrimaries of skcolorspace_primaries_mojom_traits.h fails on a
        // non-finite value, and the enclosing Read fails with it.
        let mut nan_primaries = primaries();
        nan_primaries.gY = f32::NAN;
        assert_eq!(read_color_space_primaries(&nan_primaries), None);

        let mastering = mojom::SkHdrMasteringDisplayColorVolume {
            primaries: nan_primaries.clone(),
            max_luminance: 1000.0,
            min_luminance: 0.0,
        };
        assert_eq!(read_mastering_display_color_volume(&mastering), None);

        let mut data = tone_map_mojom();
        if let Some(map) = data.headroom_adaptive_tone_map.as_mut() {
            map.gain_application_space_primaries = nan_primaries;
        }
        assert_eq!(read_adaptive_global_tone_map(&data, |_| true), None);
    }

    #[test]
    fn nested_failure_rejects_the_whole_tone_map() {
        let mut data = tone_map_mojom();
        if let Some(map) = data.headroom_adaptive_tone_map.as_mut() {
            if let Some(image) = map.alternate_images.first_mut() {
                image.hdr_headroom = f32::NAN;
            }
        }
        assert_eq!(read_adaptive_global_tone_map(&data, |_| true), None);
    }

    #[test]
    fn tone_map_is_read_and_checked_by_the_caller_rule() {
        let data = tone_map_mojom();
        let read = read_adaptive_global_tone_map(&data, |_| true);
        assert!(read.is_some());
        assert_eq!(
            read.as_ref()
                .and_then(|map| map.headroom_adaptive_tone_map.as_ref())
                .map(|map| map.alternate_images.len()),
            Some(1)
        );
        // The caller's isValid() can reject a tone map that reads correctly.
        assert_eq!(read_adaptive_global_tone_map(&data, |_| false), None);
        // The conversion back to the mojom type gives the same data.
        let Some(map) = read else {
            panic!("the tone map should read");
        };
        assert_eq!(mojom::SkHdrAdaptiveGlobalToneMap::from(&map), data);
    }

    #[test]
    fn absent_headroom_map_stays_absent() {
        let data = mojom::SkHdrAdaptiveGlobalToneMap {
            hdr_reference_white: 80.0,
            headroom_adaptive_tone_map: None,
        };
        let read = read_adaptive_global_tone_map(&data, |_| true);
        assert_eq!(
            read,
            Some(AdaptiveGlobalToneMap {
                hdr_reference_white: 80.0,
                headroom_adaptive_tone_map: None,
            })
        );
    }
}
