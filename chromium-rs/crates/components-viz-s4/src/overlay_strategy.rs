// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/viz/common/display/overlay_strategy.h` and `.cc`.
//!
//! The `kUnderlayCast` entry exists only with the Cargo feature
//! `cast-overlay-strategy`, which stands for `ENABLE_CAST_OVERLAY_STRATEGY`.
//! That flag is off in Linux and ChromeOS builds. The last two entries have
//! explicit values in the C++ (6 and 7), so they keep them with or without
//! the feature.

/// `viz::OverlayStrategy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayStrategy {
    Unknown = 0,
    NoStrategyUsed = 1,
    Fullscreen = 2,
    SingleOnTop = 3,
    Underlay = 4,
    #[cfg(feature = "cast-overlay-strategy")]
    UnderlayCast = 5,
    NoStrategyAllFail = 6,
    NoStrategyFailMin = 7,
}

impl OverlayStrategy {
    /// `OverlayStrategy::kMaxValue`, which is `kNoStrategyFailMin`.
    pub const MAX_VALUE: OverlayStrategy = OverlayStrategy::NoStrategyFailMin;
}

/// `viz::ParseOverlayStrategies`. The strategies are separated by commas. Each
/// one has its white space removed, and empty names are skipped. Names that
/// are not known are skipped too, as the C++ logs them and goes on.
pub fn parse_overlay_strategies(strategies_string: &[u8]) -> Vec<OverlayStrategy> {
    strategies_string
        .split(|byte| *byte == b',')
        .map(trim_ascii_whitespace)
        .filter(|name| !name.is_empty())
        .filter_map(|name| match name {
            b"single-fullscreen" => Some(OverlayStrategy::Fullscreen),
            b"single-on-top" => Some(OverlayStrategy::SingleOnTop),
            b"underlay" => Some(OverlayStrategy::Underlay),
            #[cfg(feature = "cast-overlay-strategy")]
            b"cast" => Some(OverlayStrategy::UnderlayCast),
            _ => None,
        })
        .collect()
}

/// Trims the six ASCII whitespace characters, as `base::TRIM_WHITESPACE` does
/// on a `std::string`.
fn trim_ascii_whitespace(bytes: &[u8]) -> &[u8] {
    let is_space = |b: &u8| matches!(*b, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r');
    let start = bytes
        .iter()
        .position(|b| !is_space(b))
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|b| !is_space(b))
        .map_or(start, |last| last + 1);
    bytes.get(start..end).unwrap_or(&[])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_empty_list() {
        assert!(parse_overlay_strategies(b"").is_empty());
    }

    #[test]
    fn parse_full_list() {
        let strategies = parse_overlay_strategies(b"single-fullscreen,single-on-top,underlay,cast");
        #[cfg(not(feature = "cast-overlay-strategy"))]
        let expected = vec![
            OverlayStrategy::Fullscreen,
            OverlayStrategy::SingleOnTop,
            OverlayStrategy::Underlay,
        ];
        #[cfg(feature = "cast-overlay-strategy")]
        let expected = vec![
            OverlayStrategy::Fullscreen,
            OverlayStrategy::SingleOnTop,
            OverlayStrategy::Underlay,
            OverlayStrategy::UnderlayCast,
        ];
        assert_eq!(strategies, expected);
    }

    #[test]
    fn parse_list_without_cast_feature_skips_cast() {
        let strategies = parse_overlay_strategies(b"single-fullscreen,cast,underlay");
        #[cfg(not(feature = "cast-overlay-strategy"))]
        assert_eq!(
            strategies,
            vec![OverlayStrategy::Fullscreen, OverlayStrategy::Underlay]
        );
        #[cfg(feature = "cast-overlay-strategy")]
        assert_eq!(
            strategies,
            vec![
                OverlayStrategy::Fullscreen,
                OverlayStrategy::UnderlayCast,
                OverlayStrategy::Underlay
            ]
        );
    }

    #[test]
    fn bad_value() {
        // "bad-value" does not name an overlay strategy, so it is skipped.
        let strategies = parse_overlay_strategies(b"single-fullscreen,bad-value,underlay");
        assert_eq!(
            strategies,
            vec![OverlayStrategy::Fullscreen, OverlayStrategy::Underlay]
        );
    }

    #[test]
    fn white_space_and_empty_names_are_skipped() {
        assert_eq!(
            parse_overlay_strategies(b" underlay \t,, single-on-top \x0B,"),
            vec![OverlayStrategy::Underlay, OverlayStrategy::SingleOnTop]
        );
    }

    #[test]
    fn enum_values_match_cpp() {
        #[cfg(feature = "cast-overlay-strategy")]
        assert_eq!(OverlayStrategy::UnderlayCast as i32, 5);
        assert_eq!(OverlayStrategy::NoStrategyAllFail as i32, 6);
        assert_eq!(OverlayStrategy::MAX_VALUE as i32, 7);
        assert_eq!(OverlayStrategy::Unknown as i32, 0);
        assert_eq!(OverlayStrategy::Underlay as i32, 4);
    }
}
